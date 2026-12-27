//! Orphaned agent children: MCP servers, subagents and background sessions whose parent
//! coding agent has exited. Shared long-running MCP daemons are left alone.

use crate::agents::catalog;
use crate::agents::tools::DefaultToolClassifier;
use crate::agents::{AgentTool, AgentsReport, ToolClassifier, ToolKind};
use crate::model::ProcessInfo;
use crate::process::ProcessTable;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// One leftover child process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrphanChild {
    /// PID.
    #[serde(default)]
    pub pid: u32,
    /// Parent PID, when known.
    #[serde(default)]
    pub ppid: Option<u32>,
    /// Process name.
    #[serde(default)]
    pub name: String,
    /// `mcp_server`, `subagent` or `session`.
    #[serde(default)]
    pub kind: String,
    /// Resident memory in bytes.
    #[serde(default)]
    pub memory_bytes: u64,
    /// CPU percent of one core.
    #[serde(default)]
    pub cpu_percent: f32,
}

/// Children grouped by process group / session after their agent exited.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrphanGroup {
    /// Stable id (`orphan:<session>`).
    pub id: String,
    /// Process-group or session key.
    pub session: String,
    /// Combined RAM.
    #[serde(default)]
    pub memory_bytes: u64,
    /// Combined CPU.
    #[serde(default)]
    pub cpu_percent: f32,
    /// True when this looks like a shared, intentional daemon — never recommend a stop.
    #[serde(default)]
    pub shared: bool,
    /// Why a shared daemon is protected, when [`Self::shared`] is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_reason: Option<String>,
    /// Children in the group.
    #[serde(default)]
    pub children: Vec<OrphanChild>,
    /// A port entry to review, when one of the children holds a listener.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_id: Option<String>,
}

fn looks_mcp(p: &ProcessInfo) -> bool {
    DefaultToolClassifier.classify(p, &[]).kind == ToolKind::McpServer
}

fn looks_subagent(p: &ProcessInfo) -> bool {
    let n = catalog::norm(&p.name);
    n.contains("subagent")
        || p.cmdline
            .iter()
            .any(|a| a.contains("subagent") || a == "--agent")
}

fn looks_session(p: &ProcessInfo) -> bool {
    catalog::identify(p).is_some()
        || p.cmdline.iter().any(|a| {
            matches!(
                catalog::basename(a).as_str(),
                "claude" | "codex" | "gemini" | "agy" | "grok" | "opencode" | "copilot"
            )
        })
}

fn session_key(table: &ProcessTable, p: &ProcessInfo) -> String {
    let mut root = p.pid;
    let mut current = p.ppid;
    for _ in 0..16 {
        let Some(ppid) = current else { break };
        if ppid <= 1 {
            break;
        }
        if table.get(ppid).is_none() {
            return format!("ppid:{ppid}");
        }
        root = ppid;
        current = table.get(ppid).and_then(|x| x.ppid);
    }
    format!("pid:{root}")
}

fn parent_gone(table: &ProcessTable, p: &ProcessInfo) -> bool {
    match p.ppid {
        None => false,
        Some(0) | Some(1) => true,
        Some(ppid) => table.get(ppid).is_none(),
    }
}

fn live_agent_owns(report: &AgentsReport, pid: u32) -> bool {
    report
        .agents
        .iter()
        .any(|a| a.pid == pid || a.process_ids.contains(&pid))
}

fn shared_daemon(p: &ProcessInfo, report: &AgentsReport) -> Option<String> {
    let cmd = p.command().to_ascii_lowercase();
    if cmd.contains("mcp") && (cmd.contains("--daemon") || cmd.contains(" serve")) {
        // A daemon flag is not enough on its own; require that a running agent still
        // references the same server, or that the parent is a live non-agent supervisor.
        let referenced = report.agents.iter().any(|a| {
            a.capabilities.mcp_servers.iter().any(|s| {
                s.runtime.pids.contains(&p.pid)
                    || s.launch
                        .as_ref()
                        .and_then(|l| l.package.as_deref())
                        .is_some_and(|pkg| cmd.contains(&pkg.to_ascii_lowercase()))
            })
        });
        if referenced {
            return Some("A running agent still uses this MCP server.".into());
        }
    }
    let owners: HashSet<&str> = report
        .agents
        .iter()
        .filter(|a| {
            a.tools.iter().any(|t: &AgentTool| t.pid == p.pid)
                || a.capabilities
                    .mcp_servers
                    .iter()
                    .any(|s| s.runtime.pids.contains(&p.pid))
        })
        .map(|a| a.product.as_str())
        .collect();
    if owners.len() > 1 {
        return Some("More than one running agent uses this MCP server.".into());
    }
    None
}

/// Detect orphaned children that no live agent owns.
pub fn detect(
    table: &ProcessTable,
    report: &AgentsReport,
    entries: &[crate::model::PortEntry],
) -> Vec<OrphanGroup> {
    let mut groups: BTreeMap<String, OrphanGroup> = BTreeMap::new();
    for p in table.iter() {
        if live_agent_owns(report, p.pid) {
            continue;
        }
        if catalog::identify(p).is_some_and(|prod| {
            matches!(
                prod.kind,
                catalog::AgentKind::Ide | catalog::AgentKind::Desktop | catalog::AgentKind::Tool
            )
        }) {
            continue;
        }
        let kind = if looks_mcp(p) {
            "mcp_server"
        } else if looks_subagent(p) {
            "subagent"
        } else if looks_session(p) && parent_gone(table, p) {
            "session"
        } else {
            continue;
        };
        if !parent_gone(table, p) && kind != "session" {
            // Parent still alive: either a live agent (already skipped) or a user shell /
            // supervisor. Shared intentional servers keep a live parent.
            if table.get(p.ppid.unwrap_or(0)).is_some() {
                continue;
            }
        }
        if !parent_gone(table, p) {
            continue;
        }
        let shared_reason = shared_daemon(p, report);
        let session = session_key(table, p);
        let entry_id = entries
            .iter()
            .find(|e| e.pids.contains(&p.pid) || e.pid == Some(p.pid))
            .map(|e| e.id.clone());
        let group = groups.entry(session.clone()).or_insert(OrphanGroup {
            id: format!("orphan:{session}"),
            session,
            memory_bytes: 0,
            cpu_percent: 0.0,
            shared: false,
            shared_reason: None,
            children: Vec::new(),
            entry_id: None,
        });
        if shared_reason.is_some() {
            group.shared = true;
            group.shared_reason = shared_reason;
        }
        group.memory_bytes += p.memory_bytes;
        group.cpu_percent += p.cpu_percent;
        if group.entry_id.is_none() {
            group.entry_id = entry_id;
        }
        group.children.push(OrphanChild {
            pid: p.pid,
            ppid: p.ppid,
            name: p.name.clone(),
            kind: kind.into(),
            memory_bytes: p.memory_bytes,
            cpu_percent: p.cpu_percent,
        });
    }
    groups
        .into_values()
        .filter(|g| !g.children.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::AgentsReport;

    fn proc(pid: u32, ppid: u32, name: &str, cmd: &[&str]) -> ProcessInfo {
        ProcessInfo {
            pid,
            ppid: Some(ppid),
            name: name.into(),
            exe: None,
            cmdline: cmd.iter().map(|s| (*s).to_string()).collect(),
            cwd: None,
            uid: Some(501),
            user: Some("dev".into()),
            start_time: 1,
            start_token: u64::from(pid),
            memory_bytes: 8 * 1024 * 1024,
            cpu_percent: 1.5,
        }
    }

    #[test]
    fn flags_mcp_whose_parent_exited_and_skips_live_parents() {
        let procs = [
            proc(1, 0, "launchd", &["launchd"]),
            proc(
                40,
                1,
                "npx",
                &["npx", "-y", "@modelcontextprotocol/server-github"],
            ),
            proc(50, 9, "npx", &["npx", "-y", "other-mcp"]),
            proc(9, 1, "zsh", &["zsh"]),
        ]
        .into_iter()
        .map(|p| (p.pid, p))
        .collect();
        let table = ProcessTable::from_processes(procs, 999);
        let report = AgentsReport::default();
        let groups = detect(&table, &report, &[]);
        assert!(groups
            .iter()
            .any(|g| g.children.iter().any(|c| c.pid == 40)));
        assert!(!groups
            .iter()
            .any(|g| g.children.iter().any(|c| c.pid == 50)));
    }

    #[test]
    fn parent_shells_and_ides_are_never_orphan_stop_candidates() {
        let procs = [
            proc(1, 0, "launchd", &["launchd"]),
            proc(9, 1, "zsh", &["zsh"]),
            proc(80, 1, "Cursor", &["Cursor"]),
            proc(
                40,
                1,
                "npx",
                &["npx", "-y", "@modelcontextprotocol/server-github"],
            ),
        ]
        .into_iter()
        .map(|p| (p.pid, p))
        .collect();
        let table = ProcessTable::from_processes(procs, 999);
        let groups = detect(&table, &AgentsReport::default(), &[]);
        assert!(groups
            .iter()
            .any(|g| g.children.iter().any(|c| c.pid == 40)));
        assert!(!groups
            .iter()
            .any(|g| g.children.iter().any(|c| c.pid == 9 || c.pid == 80)));
    }

    #[test]
    fn shared_orphan_groups_do_not_recommend_a_stop() {
        let report = AgentsReport {
            orphans: vec![OrphanGroup {
                id: "orphan:shared".into(),
                session: "shared".into(),
                memory_bytes: 1,
                cpu_percent: 0.0,
                shared: true,
                shared_reason: Some("A running agent still uses this MCP server.".into()),
                children: vec![OrphanChild {
                    pid: 40,
                    ppid: Some(1),
                    name: "npx".into(),
                    kind: "mcp_server".into(),
                    memory_bytes: 1,
                    cpu_percent: 0.0,
                }],
                entry_id: Some("tcp:6274".into()),
            }],
            ..AgentsReport::default()
        };
        let items = crate::attention::attention(None, Some(&report), vec![]);
        assert!(items
            .iter()
            .all(|item| item.rule != crate::attention::RuleId::OrphanChild));
    }
}
