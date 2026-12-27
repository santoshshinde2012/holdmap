//! "Needs you": the short list of things worth a look, shared by the CLI, MCP and desktop.
//!
//! Each rule is a small [`AttentionRule`]; [`attention`] runs the default set over one scan and
//! agents report, adds items from other sources (opt-in analyzers) and sorts the result.
//! Only facts already in the report are used; nothing is read or probed here.

use crate::agents::{AccessLevel, AccessTopic, Agent, AgentsReport, McpServerCapability};
use crate::model::{Exposure, PortEntry};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Which rule raised an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleId {
    /// An agent listens on all interfaces.
    Exposed,
    /// An agent runs as root.
    Root,
    /// An agent was started with wider access than usual.
    Elevated,
    /// A documented setting widens what an agent may do without asking.
    Settings,
    /// MCP servers whose runner downloads an unpinned package.
    Unpinned,
    /// A dev server no agent started is open to the network.
    ExposedPort,
    /// A leftover or long-running dev server, especially after its agent exited.
    Leftover,
    /// An agent's retained RAM samples are rising.
    RisingRam,
    /// A skill or MCP config changed since it was last trusted.
    TrustChanged,
    /// Open findings from an approved analyzer.
    Analyzer,
    /// The same port is claimed by two worktrees of one repository.
    WorktreeCollision,
    /// A worktree's agent exited while its servers are still running.
    LeftoverWorktree,
    /// MCP servers, subagents or sessions whose parent agent has exited.
    OrphanChild,
    /// Unpinned npx/uvx or a `:latest` image tag.
    SupplyChain,
    /// Remote MCP endpoint posture (plain HTTP, legacy SSE, missing auth, duplicates).
    RemoteMcp,
    /// Repo-scoped hooks, auto-approve or API endpoint overrides.
    RepoPosture,
    /// Local AI daemons or agent HTTP servers reachable beyond loopback, or high-risk loopback control ports.
    AiExposure,
    /// Shell-wrapped MCP launches or the same server name in user and project configs.
    McpLaunch,
}

/// How urgent an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    /// Worth a look.
    Medium,
    /// Look now.
    High,
}

/// Where an item leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "view", rename_all = "snake_case")]
pub enum Target {
    /// An agent card.
    Agents {
        /// Agent id.
        #[serde(rename = "agentId")]
        agent_id: String,
    },
    /// A port row.
    List {
        /// Port entry id.
        #[serde(rename = "entryId")]
        entry_id: String,
    },
}

/// A stop to review when stopping is the usual fix. Front ends always show the plan first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Stop {
    /// One port entry.
    Entry {
        /// Port entry id.
        #[serde(rename = "entryId")]
        entry_id: String,
    },
    /// Everything an agent started.
    Agent {
        /// Agent id.
        #[serde(rename = "agentId")]
        agent_id: String,
    },
}

/// One "needs you" item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionItem {
    /// Stable id (`rule:subject`).
    pub id: String,
    /// The rule that raised it.
    pub rule: RuleId,
    /// How urgent.
    pub severity: Urgency,
    /// One line.
    pub title: String,
    /// Why it matters or what to check.
    pub detail: String,
    /// Where it leads.
    pub target: Target,
    /// The stop to review, when stopping is the usual fix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<Stop>,
}

/// A skill or MCP config that changed since it was last trusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustChange {
    /// Stable id (`skill:…` or `mcp:…`).
    pub id: String,
    /// Display name.
    pub name: String,
    /// `skill` or `mcp`.
    pub kind: TrustKind,
    /// Running agent this change belongs to, when one is known.
    pub agent_id: Option<String>,
}

/// What changed since it was last trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustKind {
    /// A skill folder.
    Skill,
    /// An MCP config file.
    Mcp,
}

/// What rules look at.
pub struct Facts<'a> {
    /// The latest port scan, when there is one.
    pub entries: Option<&'a [PortEntry]>,
    /// The latest agents report, when there is one.
    pub report: Option<&'a AgentsReport>,
    /// Unix seconds used for leftover-server age. `0` means the current clock.
    pub now_secs: u64,
    /// Skills and MCP configs that changed since they were last trusted.
    pub changed: &'a [TrustChange],
}

impl<'a> Facts<'a> {
    /// Scan and report only; leftover age uses the current clock.
    pub fn scan(entries: Option<&'a [PortEntry]>, report: Option<&'a AgentsReport>) -> Self {
        Self {
            entries,
            report,
            now_secs: 0,
            changed: &[],
        }
    }
}

/// Orphaned leftover: a dev server whose agent is gone, after this many seconds.
pub const ORPHAN_SECS: u64 = 4 * 3600;
/// Long-running leftover: any dev server still up after this many seconds.
pub const LONG_RUNNING_SECS: u64 = 12 * 3600;
/// Rising RAM needs at least this many retained samples.
pub const RISING_RAM_SAMPLES: usize = 3;
/// Rising RAM needs the samples to span at least this many milliseconds.
pub const RISING_RAM_SPAN_MS: u64 = 15 * 60 * 1000;

/// One rule: facts in, items out.
pub trait AttentionRule: Send + Sync {
    /// Items this rule raises.
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem>;
}

/// The access headline shown on agent cards: level and one short phrase.
pub fn access_headline(agent: &Agent) -> (AccessLevel, String) {
    let fact = |topic: AccessTopic| agent.access.facts.iter().find(|f| f.topic == topic);
    let order = [
        AccessTopic::User,
        AccessTopic::Sandbox,
        AccessTopic::Approvals,
        AccessTopic::Network,
        AccessTopic::Privacy,
    ];
    if agent.access.root {
        return (AccessLevel::Elevated, "Runs as root".into());
    }
    let elevated: Vec<&str> = order
        .iter()
        .filter(|t| fact(**t).is_some_and(|f| f.level == AccessLevel::Elevated))
        .map(|t| topic_label(*t))
        .collect();
    if !elevated.is_empty() {
        return (
            AccessLevel::Elevated,
            format!("{}: wider than usual", elevated.join(" & ")),
        );
    }
    if let Some(f) = order
        .iter()
        .filter_map(|t| fact(*t))
        .find(|f| f.level == AccessLevel::Restricted)
    {
        return (AccessLevel::Restricted, f.summary.clone());
    }
    if order
        .iter()
        .all(|t| fact(*t).is_none_or(|f| f.level == AccessLevel::Unknown))
    {
        return (AccessLevel::Unknown, "Access not reported".into());
    }
    let text = if agent.access.mine {
        "Your account's access".to_string()
    } else {
        format!(
            "Runs as {}",
            agent.access.user.as_deref().unwrap_or("another user")
        )
    };
    (AccessLevel::Standard, text)
}

fn topic_label(t: AccessTopic) -> &'static str {
    match t {
        AccessTopic::User => "Account",
        AccessTopic::Sandbox => "Sandbox",
        AccessTopic::Approvals => "Approvals",
        AccessTopic::Network => "Network",
        AccessTopic::Privacy => "Privacy",
    }
}

fn agent_target(agent: &Agent) -> Target {
    Target::Agents {
        agent_id: agent.id.clone(),
    }
}

fn agents<'a>(facts: &'a Facts<'_>) -> &'a [Agent] {
    facts.report.map(|r| r.agents.as_slice()).unwrap_or(&[])
}

/// Agents listening on all interfaces.
pub struct ExposedAgents;

impl AttentionRule for ExposedAgents {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        agents(facts)
            .iter()
            .filter_map(|a| {
                let open: Vec<String> = a
                    .ports
                    .iter()
                    .filter(|p| p.exposure == Exposure::AllInterfaces)
                    .map(|p| format!(":{}", p.port))
                    .collect();
                (!open.is_empty()).then(|| AttentionItem {
                    id: format!("exposed:{}", a.id),
                    rule: RuleId::Exposed,
                    severity: Urgency::High,
                    title: format!("{} is listening on all interfaces", a.name),
                    detail: format!(
                        "{} can be reached from other machines on your network.",
                        open.join(", ")
                    ),
                    target: agent_target(a),
                    stop: Some(Stop::Agent {
                        agent_id: a.id.clone(),
                    }),
                })
            })
            .collect()
    }
}

/// Root agents, else agents started with wider access than usual.
pub struct WideAccess;

impl AttentionRule for WideAccess {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        agents(facts)
            .iter()
            .filter_map(|a| {
                if a.access.root {
                    return Some(AttentionItem {
                        id: format!("root:{}", a.id),
                        rule: RuleId::Root,
                        severity: Urgency::High,
                        title: format!("{} runs as root", a.name),
                        detail: "Everything it starts gets administrator rights.".into(),
                        target: agent_target(a),
                        stop: None,
                    });
                }
                let (level, text) = access_headline(a);
                (level == AccessLevel::Elevated).then(|| AttentionItem {
                    id: format!("elevated:{}", a.id),
                    rule: RuleId::Elevated,
                    severity: Urgency::Medium,
                    title: format!("{} has wider access than usual", a.name),
                    detail: format!(
                        "{}: started with flags that skip approvals or the sandbox.",
                        text.strip_suffix(": wider than usual").unwrap_or(&text)
                    ),
                    target: agent_target(a),
                    stop: None,
                })
            })
            .collect()
    }
}

/// Documented settings that widen what an agent may do without asking.
pub const RISKY_SETTINGS: &[(&str, &str, &str)] = &[
    (
        "permissions.defaultMode",
        "bypassPermissions",
        "skips every permission prompt",
    ),
    (
        "approval_policy",
        "never",
        "never asks before running commands",
    ),
    (
        "sandbox_mode",
        "danger-full-access",
        "runs without a sandbox",
    ),
];

/// Risky documented settings.
pub struct RiskySettings;

impl AttentionRule for RiskySettings {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let mut out = Vec::new();
        for a in agents(facts) {
            for s in &a.capabilities.settings {
                let Some((_, _, why)) = RISKY_SETTINGS
                    .iter()
                    .find(|(k, v, _)| *k == s.key && *v == s.value)
                else {
                    continue;
                };
                out.push(AttentionItem {
                    id: format!("settings:{}:{}", a.id, s.key),
                    rule: RuleId::Settings,
                    severity: Urgency::Medium,
                    title: format!("{} {why}", a.name),
                    detail: format!("{} = {} in {}", s.key, s.value, short_path(&s.source_path)),
                    target: agent_target(a),
                    stop: None,
                });
            }
        }
        out
    }
}

/// The last two path components, "/"-joined (enough to recognise the file).
fn short_path(path: &std::path::Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let parts: Vec<&str> = text.split('/').collect();
    parts[parts.len().saturating_sub(2)..].join("/")
}

/// Whether a server's runner downloads what it starts with no exact version or digest named.
pub fn is_unpinned(s: &McpServerCapability) -> bool {
    s.enabled != Some(false)
        && s.launch
            .as_ref()
            .is_some_and(|l| l.pinned == Some(false) && l.runner.fetches())
}

/// "npx @scope/pkg", or the remote host, or the transport.
pub fn launch_line(s: &McpServerCapability) -> String {
    use crate::agents::{McpRunner, McpTransport};
    if let Some(l) = &s.launch {
        let runner = match l.runner {
            McpRunner::Interpreter => "script",
            other => other.label(),
        };
        return match &l.package {
            Some(p) if !p.is_empty() => format!("{runner} {p}"),
            _ => runner.to_string(),
        };
    }
    if let Some(host) = &s.remote_host {
        return host.clone();
    }
    match s.transport {
        McpTransport::Unknown => "transport unknown".into(),
        McpTransport::Stdio => "stdio".into(),
        McpTransport::Http => "http".into(),
        McpTransport::Sse => "sse".into(),
    }
}

/// MCP servers that can change on the next launch.
pub struct UnpinnedMcp;

impl AttentionRule for UnpinnedMcp {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        agents(facts)
            .iter()
            .filter_map(|a| {
                let unpinned: Vec<&McpServerCapability> = a
                    .capabilities
                    .mcp_servers
                    .iter()
                    .filter(|s| is_unpinned(s))
                    .collect();
                if unpinned.is_empty() {
                    return None;
                }
                let list = unpinned
                    .iter()
                    .take(2)
                    .map(|s| format!("{} ({})", s.name, launch_line(s)))
                    .collect::<Vec<_>>()
                    .join(", ");
                let more = if unpinned.len() > 2 {
                    format!(" and {} more", unpinned.len() - 2)
                } else {
                    String::new()
                };
                let n = unpinned.len();
                Some(AttentionItem {
                    id: format!("unpinned:{}", a.id),
                    rule: RuleId::Unpinned,
                    severity: Urgency::Medium,
                    title: format!(
                        "{}: {n} MCP {} pinned",
                        a.name,
                        if n == 1 {
                            "server isn't"
                        } else {
                            "servers aren't"
                        }
                    ),
                    detail: format!("{list}{more} can change on the next launch."),
                    target: agent_target(a),
                    stop: None,
                })
            })
            .collect()
    }
}

/// Dev servers no agent started (shared with front-end lists).
pub fn unowned_dev_servers<'a>(
    entries: &'a [PortEntry],
    report: Option<&AgentsReport>,
) -> Vec<&'a PortEntry> {
    let owned: HashSet<&str> = report
        .map(|r| {
            r.agents
                .iter()
                .flat_map(|a| a.ports.iter().map(|p| p.entry_id.as_str()))
                .collect()
        })
        .unwrap_or_default();
    entries
        .iter()
        .filter(|e| e.is_dev && !owned.contains(e.id.as_str()))
        .collect()
}

/// Unowned dev servers open to the network.
pub struct ExposedDevServers;

impl AttentionRule for ExposedDevServers {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(entries) = facts.entries else {
            return vec![];
        };
        unowned_dev_servers(entries, facts.report)
            .into_iter()
            .filter(|e| e.exposure == Exposure::AllInterfaces)
            .map(|e| AttentionItem {
                id: format!("exposed-port:{}", e.id),
                rule: RuleId::ExposedPort,
                severity: Urgency::Medium,
                title: format!("{} on :{} is open to the network", e.label, e.port),
                detail: "Dev servers usually only need localhost.".into(),
                target: Target::List {
                    entry_id: e.id.clone(),
                },
                stop: Some(Stop::Entry {
                    entry_id: e.id.clone(),
                }),
            })
            .collect()
    }
}

fn owned_entry_ids(report: Option<&AgentsReport>) -> HashSet<&str> {
    report
        .map(|r| {
            r.agents
                .iter()
                .flat_map(|a| a.ports.iter().map(|p| p.entry_id.as_str()))
                .collect()
        })
        .unwrap_or_default()
}

fn clock(facts: &Facts<'_>) -> u64 {
    if facts.now_secs != 0 {
        facts.now_secs
    } else if let Some(report) = facts.report {
        report.taken_at_ms / 1000
    } else {
        crate::util::now_secs()
    }
}

/// Leftover or long-running dev servers, linked to the reviewed stop flow.
pub struct LeftoverDevServers;

impl AttentionRule for LeftoverDevServers {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(entries) = facts.entries else {
            return vec![];
        };
        let owned = owned_entry_ids(facts.report);
        let now = clock(facts);
        entries
            .iter()
            .filter(|e| e.is_dev)
            .filter_map(|e| {
                let start = e.process.as_ref().map(|p| p.start_time).unwrap_or(0);
                if start == 0 || now < start {
                    return None;
                }
                let age = now - start;
                let orphan = !owned.contains(e.id.as_str());
                if orphan && age >= ORPHAN_SECS {
                    let long = age >= LONG_RUNNING_SECS;
                    return Some(AttentionItem {
                        id: format!("leftover:{}", e.id),
                        rule: RuleId::Leftover,
                        severity: if long { Urgency::High } else { Urgency::Medium },
                        title: format!(
                            "{} on :{} is still running after its agent exited",
                            e.label, e.port
                        ),
                        detail: format!(
                            "Up for {}. Review a stop if you no longer need it.",
                            crate::util::human_duration(age)
                        ),
                        target: Target::List {
                            entry_id: e.id.clone(),
                        },
                        stop: Some(Stop::Entry {
                            entry_id: e.id.clone(),
                        }),
                    });
                }
                if age >= LONG_RUNNING_SECS {
                    return Some(AttentionItem {
                        id: format!("leftover:{}", e.id),
                        rule: RuleId::Leftover,
                        severity: Urgency::Medium,
                        title: format!("{} on :{} has been running a long time", e.label, e.port),
                        detail: format!(
                            "Up for {}. Review a stop if this server was left behind.",
                            crate::util::human_duration(age)
                        ),
                        target: Target::List {
                            entry_id: e.id.clone(),
                        },
                        stop: Some(Stop::Entry {
                            entry_id: e.id.clone(),
                        }),
                    });
                }
                None
            })
            .collect()
    }
}

/// Rising agent RAM from the retained `memory-samples.json` trend.
pub struct RisingRam;

impl AttentionRule for RisingRam {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(report) = facts.report else {
            return vec![];
        };
        report
            .memory
            .iter()
            .filter_map(|row| {
                if row.trend.direction != crate::transparency::TrendDirection::Rising {
                    return None;
                }
                if row.trend.samples.len() < RISING_RAM_SAMPLES {
                    return None;
                }
                let first = row.trend.samples.first()?;
                let last = row.trend.samples.last()?;
                if last.at_ms.saturating_sub(first.at_ms) < RISING_RAM_SPAN_MS {
                    return None;
                }
                let agent = report.agents.iter().find(|a| a.id == row.agent_id)?;
                Some(AttentionItem {
                    id: format!("rising-ram:{}", agent.id),
                    rule: RuleId::RisingRam,
                    severity: Urgency::Medium,
                    title: format!("{} RAM is rising", agent.name),
                    detail: row.trend.rule.clone(),
                    target: agent_target(agent),
                    stop: None,
                })
            })
            .collect()
    }
}

/// Skills or MCP configs that changed since they were last trusted.
pub struct ChangedTrust;

impl AttentionRule for ChangedTrust {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        facts
            .changed
            .iter()
            .map(|change| {
                let kind = match change.kind {
                    TrustKind::Skill => "skill",
                    TrustKind::Mcp => "MCP config",
                };
                let target = change
                    .agent_id
                    .as_ref()
                    .map(|id| Target::Agents {
                        agent_id: id.clone(),
                    })
                    .or_else(|| {
                        facts.report.and_then(|r| {
                            r.agents.first().map(|a| Target::Agents {
                                agent_id: a.id.clone(),
                            })
                        })
                    })
                    .unwrap_or(Target::List {
                        entry_id: change.id.clone(),
                    });
                AttentionItem {
                    id: format!("trust-changed:{}", change.id),
                    rule: RuleId::TrustChanged,
                    severity: Urgency::Medium,
                    title: format!("{} {kind} changed since you trusted it", change.name),
                    detail: "Review the change before trusting the new version.".into(),
                    target,
                    stop: None,
                }
            })
            .collect()
    }
}

/// The built-in rules, in the order their items are gathered.
pub fn default_rules() -> Vec<Box<dyn AttentionRule>> {
    vec![
        Box::new(ExposedAgents),
        Box::new(WideAccess),
        Box::new(RiskySettings),
        Box::new(UnpinnedMcp),
        Box::new(ExposedDevServers),
        Box::new(LeftoverDevServers),
        Box::new(RisingRam),
        Box::new(ChangedTrust),
        Box::new(WorktreeCollisions),
        Box::new(LeftoverWorktrees),
        Box::new(OrphanChildren),
        Box::new(SupplyChainWatch),
        Box::new(RemoteMcpPosture),
        Box::new(RepoPosture),
        Box::new(AiDaemonExposure),
        Box::new(McpLaunchPosture),
    ]
}

/// Same port claimed across worktrees of one repository.
pub struct WorktreeCollisions;

impl AttentionRule for WorktreeCollisions {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(report) = facts.report else {
            return vec![];
        };
        report
            .worktrees
            .collisions
            .iter()
            .map(|c| {
                let entry_id = c.entry_ids.first().cloned().unwrap_or_default();
                AttentionItem {
                    id: format!(
                        "worktree-collision:{}:{}:{}",
                        c.repo,
                        match c.protocol {
                            crate::model::Protocol::Tcp => "tcp",
                            crate::model::Protocol::Udp => "udp",
                        },
                        c.port
                    ),
                    rule: RuleId::WorktreeCollision,
                    severity: Urgency::High,
                    title: format!(
                        "{}: :{} is claimed by worktrees {}",
                        c.repo,
                        c.port,
                        c.worktrees.join(" and ")
                    ),
                    detail: "Two checkouts of the same repository are competing for one port."
                        .into(),
                    target: if entry_id.is_empty() {
                        Target::List {
                            entry_id: format!("tcp:{}", c.port),
                        }
                    } else {
                        Target::List { entry_id }
                    },
                    stop: c.entry_ids.first().map(|id| Stop::Entry {
                        entry_id: id.clone(),
                    }),
                }
            })
            .collect()
    }
}

/// Worktree whose agent exited while servers stayed up.
pub struct LeftoverWorktrees;

impl AttentionRule for LeftoverWorktrees {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(report) = facts.report else {
            return vec![];
        };
        report
            .worktrees
            .leftover
            .iter()
            .map(|w| {
                let entry_id = w.entry_ids.first().cloned();
                AttentionItem {
                    id: format!("leftover-worktree:{}:{}", w.repo, w.worktree),
                    rule: RuleId::LeftoverWorktree,
                    severity: Urgency::High,
                    title: format!(
                        "{} · {} still has servers after its agent exited",
                        w.repo, w.worktree
                    ),
                    detail: if w.ports.is_empty() {
                        "Processes from that worktree are still running.".into()
                    } else {
                        format!(
                            "Ports {} are still held. Review a stop if you no longer need them.",
                            w.ports
                                .iter()
                                .map(|p| format!(":{p}"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    },
                    target: match &entry_id {
                        Some(id) => Target::List {
                            entry_id: id.clone(),
                        },
                        None => Target::List {
                            entry_id: w.worktree.clone(),
                        },
                    },
                    stop: entry_id.map(|id| Stop::Entry { entry_id: id }),
                }
            })
            .collect()
    }
}

/// Orphaned MCP servers, subagents and background sessions.
pub struct OrphanChildren;

impl AttentionRule for OrphanChildren {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(report) = facts.report else {
            return vec![];
        };
        report
            .orphans
            .iter()
            .filter(|g| !g.shared)
            .map(|g| {
                let names = g
                    .children
                    .iter()
                    .take(3)
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                AttentionItem {
                    id: g.id.clone(),
                    rule: RuleId::OrphanChild,
                    severity: Urgency::High,
                    title: format!(
                        "{} leftover {} after the agent exited",
                        g.children.len(),
                        if g.children.len() == 1 {
                            "process"
                        } else {
                            "processes"
                        }
                    ),
                    detail: format!(
                        "{names} · RAM {} MiB · CPU {:.0}%. Review a stop if you no longer need them.",
                        (g.memory_bytes as f64 / 1024.0 / 1024.0).round() as u64,
                        g.cpu_percent
                    ),
                    target: match &g.entry_id {
                        Some(id) => Target::List {
                            entry_id: id.clone(),
                        },
                        None => Target::List {
                            entry_id: g.id.clone(),
                        },
                    },
                    stop: g.entry_id.clone().map(|id| Stop::Entry { entry_id: id }),
                }
            })
            .collect()
    }
}

/// Unpinned fetch launches and `:latest` image tags.
pub struct SupplyChainWatch;

impl AttentionRule for SupplyChainWatch {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(report) = facts.report else {
            return vec![];
        };
        report
            .inventory
            .launches
            .iter()
            .filter(|l| l.exposure.is_some())
            .map(|l| {
                let who = l.launchers.first().cloned().unwrap_or_default();
                let agent_id = report
                    .agents
                    .iter()
                    .find(|a| who.starts_with(&a.product))
                    .map(|a| a.id.clone())
                    .or_else(|| report.agents.first().map(|a| a.id.clone()))
                    .unwrap_or_else(|| "unknown".into());
                AttentionItem {
                    id: format!("supply:{}:{}", l.runner, l.package),
                    rule: RuleId::SupplyChain,
                    severity: Urgency::Medium,
                    title: format!("{} {} is a supply-chain exposure", l.runner, l.package),
                    detail: format!(
                        "{}. Who launches this: {}.",
                        l.exposure.as_deref().unwrap_or("unpinned"),
                        l.launchers.join("; ")
                    ),
                    target: Target::Agents { agent_id },
                    stop: None,
                }
            })
            .collect()
    }
}

/// Remote MCP endpoint posture from config metadata only.
pub struct RemoteMcpPosture;

impl AttentionRule for RemoteMcpPosture {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(report) = facts.report else {
            return vec![];
        };
        let mut items = Vec::new();
        for row in &report.inventory.remote {
            let mut reasons = Vec::new();
            if row.scheme == crate::inventory::RemoteScheme::Http
                && row.locality == crate::inventory::RemoteLocality::Remote
            {
                reasons.push("plain HTTP to a remote host");
            }
            if row.legacy_sse {
                reasons.push("legacy HTTP+SSE (deprecated)");
            }
            if row.auth == crate::inventory::AuthPosture::None
                && row.locality == crate::inventory::RemoteLocality::Remote
            {
                reasons.push("no auth header or OAuth field names");
            }
            if row.duplicate {
                reasons.push("the same endpoint is configured on more than one agent");
            }
            if reasons.is_empty() {
                continue;
            }
            let agent_id = report
                .agents
                .iter()
                .find(|a| a.product == row.agent)
                .map(|a| a.id.clone())
                .or_else(|| report.agents.first().map(|a| a.id.clone()))
                .unwrap_or_else(|| "unknown".into());
            items.push(AttentionItem {
                id: format!("remote-mcp:{}:{}:{}", row.agent, row.name, row.host),
                rule: RuleId::RemoteMcp,
                severity: if reasons.iter().any(|r| r.contains("plain HTTP")) {
                    Urgency::High
                } else {
                    Urgency::Medium
                },
                title: format!("{} · {} ({})", row.agent, row.name, row.host),
                detail: format!("{}.", reasons.join("; ")),
                target: Target::Agents { agent_id },
                stop: None,
            });
        }
        items
    }
}

/// Repo-scoped hooks, project MCP auto-approval, endpoint overrides and bypass modes.
pub struct RepoPosture;

impl AttentionRule for RepoPosture {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(report) = facts.report else {
            return vec![];
        };
        let mut items = Vec::new();
        for agent in &report.agents {
            items.extend(posture_items(
                &agent.id,
                &agent.name,
                &agent.capabilities,
                Some(&agent.access),
            ));
        }
        for configured in &report.configured {
            let id = report
                .agents
                .first()
                .map(|a| a.id.clone())
                .unwrap_or_else(|| format!("configured:{}", configured.product));
            items.extend(posture_items(
                &id,
                &configured.name,
                &configured.capabilities,
                None,
            ));
        }
        items
    }
}

fn posture_items(
    agent_id: &str,
    name: &str,
    capabilities: &crate::agents::AgentCapabilities,
    access: Option<&crate::agents::AgentAccess>,
) -> Vec<AttentionItem> {
    let mut items = Vec::new();
    for signal in &capabilities.posture {
        let (severity, title, detail) = match signal.kind.as_str() {
            "hooks" => (
                Urgency::High,
                format!("{name} has repo-defined lifecycle hooks"),
                format!(
                    "{} hook event{} ({}). Command bodies are not shown.",
                    signal.count,
                    if signal.count == 1 { "" } else { "s" },
                    signal.names.join(", ")
                ),
            ),
            "mcp_auto_approve" => (
                Urgency::High,
                format!("{name} auto-approves project MCP servers"),
                format!(
                    "{} in {}.",
                    signal.names.join(", "),
                    short_path(&signal.source_path)
                ),
            ),
            "endpoint_override" => (
                Urgency::High,
                format!("{name} overrides an API endpoint in repo config"),
                format!(
                    "{}{}. Values are not shown.",
                    signal.names.join(", "),
                    if signal.repo_override {
                        " (repo override)"
                    } else {
                        ""
                    }
                ),
            ),
            "auto_approve" => (
                Urgency::Medium,
                format!("{name} widens approvals in config"),
                format!(
                    "{} in {}.",
                    signal.names.join(", "),
                    short_path(&signal.source_path)
                ),
            ),
            _ => continue,
        };
        items.push(AttentionItem {
            id: format!(
                "repo-posture:{agent_id}:{}:{}",
                signal.kind,
                signal.source_path.display()
            ),
            rule: RuleId::RepoPosture,
            severity,
            title,
            detail,
            target: Target::Agents {
                agent_id: agent_id.into(),
            },
            stop: None,
        });
    }
    if access.is_some_and(|access| {
        access.facts.iter().any(|fact| {
            fact.level == crate::agents::AccessLevel::Elevated
                && (fact.summary.contains("--dangerously-skip-permissions")
                    || fact.summary.contains("--yolo")
                    || fact.summary.contains("--allow-all-tools")
                    || fact.summary.contains("bypassPermissions"))
        })
    }) {
        items.push(AttentionItem {
            id: format!("repo-posture:{agent_id}:cli-bypass"),
            rule: RuleId::RepoPosture,
            severity: Urgency::High,
            title: format!("{name} was started with a permission-bypass flag"),
            detail:
                "Running arguments skip approvals. Review the process command before leaving it up."
                    .into(),
            target: Target::Agents {
                agent_id: agent_id.into(),
            },
            stop: None,
        });
    }
    items
}

/// Local AI daemons and agent HTTP servers, from bind address and process metadata only.
pub struct AiDaemonExposure;

impl AttentionRule for AiDaemonExposure {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(entries) = facts.entries else {
            return vec![];
        };
        entries
            .iter()
            .filter(|entry| entry.state == crate::model::SocketState::Listen)
            .filter_map(|entry| {
                let label = ai_label(entry)?;
                let loopback_risk = matches!(entry.port, 4096 | 6274 | 6277);
                if entry.exposure == crate::model::Exposure::Loopback && !loopback_risk {
                    return None;
                }
                let (severity, title, detail) = if entry.exposure != crate::model::Exposure::Loopback {
                    (
                        Urgency::High,
                        format!("{label} on :{} is reachable beyond this machine", entry.port),
                        format!(
                            "Bound to {}. Local AI daemons and agent HTTP servers should stay on loopback.",
                            entry.addresses.join(", ")
                        ),
                    )
                } else {
                    (
                        Urgency::Medium,
                        format!("{label} on :{} is a local agent control server", entry.port),
                        "Loopback does not stop another local process or a DNS-rebinding page from reaching this control port.".into(),
                    )
                };
                Some(AttentionItem {
                    id: format!("ai-exposure:{}", entry.id),
                    rule: RuleId::AiExposure,
                    severity,
                    title,
                    detail,
                    target: Target::List {
                        entry_id: entry.id.clone(),
                    },
                    stop: Some(Stop::Entry {
                        entry_id: entry.id.clone(),
                    }),
                })
            })
            .collect()
    }
}

fn ai_label(entry: &crate::model::PortEntry) -> Option<&'static str> {
    let mut text = entry.label.to_ascii_lowercase();
    if let Some(process) = &entry.process {
        text.push(' ');
        text.push_str(&process.name.to_ascii_lowercase());
        text.push(' ');
        text.push_str(&process.command().to_ascii_lowercase());
    }
    if let Some(framework) = &entry.framework {
        text.push(' ');
        text.push_str(&framework.name.to_ascii_lowercase());
    }
    if text.contains("ollama") || entry.port == 11434 {
        Some("Ollama")
    } else if text.contains("lm studio") || text.contains("lmstudio") || text.contains("lm-studio")
    {
        Some("LM Studio")
    } else if text.contains("opencode") || entry.port == 4096 {
        Some("OpenCode")
    } else if text.contains("inspector") || matches!(entry.port, 6274 | 6277) {
        Some("MCP Inspector")
    } else if text.contains("mcp") && (text.contains("http") || text.contains("sse")) {
        Some("MCP HTTP server")
    } else {
        None
    }
}

/// Shell-wrapped MCP launches and shadowed names. Scope is included in the detail.
pub struct McpLaunchPosture;

impl AttentionRule for McpLaunchPosture {
    fn items(&self, facts: &Facts<'_>) -> Vec<AttentionItem> {
        let Some(report) = facts.report else {
            return vec![];
        };
        let mut items = Vec::new();
        for agent in &report.agents {
            let mut names: std::collections::BTreeMap<&str, Vec<&str>> =
                std::collections::BTreeMap::new();
            for server in &agent.capabilities.mcp_servers {
                names
                    .entry(server.name.as_str())
                    .or_default()
                    .push(server.scope.label());
                if let Some(risk) = &server.launch_risk {
                    items.push(AttentionItem {
                        id: format!("mcp-launch:{}:{}", agent.id, server.id),
                        rule: RuleId::McpLaunch,
                        severity: Urgency::High,
                        title: format!("{} · {} uses a {risk} launch", agent.name, server.name),
                        detail: format!(
                            "{} stdio server from {}. The command body is not shown.",
                            server.scope.label(),
                            short_path(&server.source_path)
                        ),
                        target: Target::Agents {
                            agent_id: agent.id.clone(),
                        },
                        stop: None,
                    });
                }
            }
            for (name, scopes) in names {
                let unique: std::collections::BTreeSet<_> = scopes.into_iter().collect();
                if unique.len() > 1 {
                    items.push(AttentionItem {
                        id: format!("mcp-launch:{}:{name}:shadow", agent.id),
                        rule: RuleId::McpLaunch,
                        severity: Urgency::Medium,
                        title: format!("{} · {name} is defined in more than one scope", agent.name),
                        detail: format!(
                            "The same MCP name appears as {}.",
                            unique.into_iter().collect::<Vec<_>>().join(" and ")
                        ),
                        target: Target::Agents {
                            agent_id: agent.id.clone(),
                        },
                        stop: None,
                    });
                }
            }
        }
        items
    }
}

/// Run `rules`, add `extra` items (for example analyzer findings), and sort: high first, then
/// by title.
pub fn collect(
    rules: &[Box<dyn AttentionRule>],
    facts: &Facts<'_>,
    extra: Vec<AttentionItem>,
) -> Vec<AttentionItem> {
    let mut items: Vec<AttentionItem> = rules.iter().flat_map(|r| r.items(facts)).collect();
    items.extend(extra);
    items.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.title.cmp(&b.title))
    });
    items
}

/// The default "needs you" list for one scan and agents report.
pub fn attention(
    entries: Option<&[PortEntry]>,
    report: Option<&AgentsReport>,
    extra: Vec<AttentionItem>,
) -> Vec<AttentionItem> {
    attention_with(entries, report, extra, 0, &[])
}

/// The default "needs you" list, with leftover age and trust-change facts.
pub fn attention_with(
    entries: Option<&[PortEntry]>,
    report: Option<&AgentsReport>,
    extra: Vec<AttentionItem>,
    now_secs: u64,
    changed: &[TrustChange],
) -> Vec<AttentionItem> {
    collect(
        &default_rules(),
        &Facts {
            entries,
            report,
            now_secs,
            changed,
        },
        extra,
    )
}

/// Agents whose items concern the agent itself (their map node is ringed).
pub fn hot_agents(items: &[AttentionItem]) -> HashSet<String> {
    items
        .iter()
        .filter_map(|i| match (&i.target, i.rule) {
            (
                Target::Agents { agent_id },
                RuleId::Root
                | RuleId::Elevated
                | RuleId::Settings
                | RuleId::RisingRam
                | RuleId::TrustChanged,
            ) => Some(agent_id.clone()),
            (Target::Agents { agent_id }, RuleId::Analyzer) if i.severity == Urgency::High => {
                Some(agent_id.clone())
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::AgentsReport;
    use crate::model::PortEntry;
    use crate::transparency::{
        AgentMemoryReport, HeadlineCounter, MemorySample, MemoryTrend, ObservedU64, TrendDirection,
    };

    fn fixture() -> (Vec<PortEntry>, AgentsReport) {
        #[derive(serde::Deserialize)]
        struct Case {
            entries: Vec<PortEntry>,
            report: AgentsReport,
        }
        let c: Case = serde_json::from_str(include_str!("../tests/fixtures/attention_case.json"))
            .expect("shared case parses");
        (c.entries, c.report)
    }

    #[test]
    fn leftover_orphan_and_long_running_link_to_stop() {
        let (entries, report) = fixture();
        let now = entries
            .iter()
            .filter_map(|e| e.process.as_ref().map(|p| p.start_time))
            .max()
            .unwrap_or(0)
            + LONG_RUNNING_SECS
            + 60;
        let items = attention_with(Some(&entries), Some(&report), vec![], now, &[]);
        let leftovers: Vec<_> = items
            .iter()
            .filter(|i| i.rule == RuleId::Leftover)
            .collect();
        assert!(
            !leftovers.is_empty(),
            "fixture servers older than 12h should be leftovers"
        );
        assert!(leftovers.iter().all(|i| i.stop.is_some()));
        assert!(leftovers
            .iter()
            .all(|i| matches!(i.target, Target::List { .. })));
    }

    #[test]
    fn leftover_ignores_unknown_start_and_fresh_servers() {
        let (mut entries, report) = fixture();
        for e in &mut entries {
            if let Some(p) = e.process.as_mut() {
                p.start_time = 1_000;
            }
        }
        let items = attention_with(Some(&entries), Some(&report), vec![], 1_000 + 60, &[]);
        assert!(items.iter().all(|i| i.rule != RuleId::Leftover));
        for e in &mut entries {
            if let Some(p) = e.process.as_mut() {
                p.start_time = 0;
            }
        }
        let items = attention_with(
            Some(&entries),
            Some(&report),
            vec![],
            1_000 + LONG_RUNNING_SECS,
            &[],
        );
        assert!(items.iter().all(|i| i.rule != RuleId::Leftover));
    }

    #[test]
    fn rising_ram_needs_samples_and_span() {
        let (_entries, mut report) = fixture();
        let agent = report.agents[0].clone();
        let sample = |at_ms, bytes| MemorySample { at_ms, bytes };
        let trend = MemoryTrend {
            samples: vec![
                sample(0, 100 * 1024 * 1024),
                sample(5 * 60 * 1000, 120 * 1024 * 1024),
                sample(20 * 60 * 1000, 140 * 1024 * 1024),
            ],
            direction: TrendDirection::Rising,
            unknown: None,
            rule: "rising".into(),
        };
        report.memory = vec![AgentMemoryReport {
            agent_id: agent.id.clone(),
            pid: agent.pid,
            started_at: agent.started_at,
            headline_bytes: 140 * 1024 * 1024,
            headline_counter: HeadlineCounter::Resident,
            headline_meaning: "resident".into(),
            headline_label: String::new(),
            headline_mixed: None,
            machine_bytes: ObservedU64::unknown("n/a"),
            share_ppm: ObservedU64::unknown("n/a"),
            resident: ObservedU64::unknown("n/a"),
            physical_footprint: ObservedU64::unknown("n/a"),
            private_bytes: ObservedU64::unknown("n/a"),
            shared_bytes: ObservedU64::unknown("n/a"),
            proportional: ObservedU64::unknown("n/a"),
            compressed: ObservedU64::unknown("n/a"),
            virtual_bytes: ObservedU64::unknown("n/a"),
            swap_bytes: ObservedU64::unknown("n/a"),
            peak_resident: ObservedU64::unknown("n/a"),
            peak_physical: ObservedU64::unknown("n/a"),
            commit_bytes: ObservedU64::unknown("n/a"),
            groups: vec![],
            processes: vec![],
            trend,
            limits: vec![],
        }];
        let items = attention_with(None, Some(&report), vec![], 1, &[]);
        assert!(items
            .iter()
            .any(|i| i.rule == RuleId::RisingRam && i.id.contains(&agent.id)));

        report.memory[0].trend.samples.truncate(2);
        let items = attention_with(None, Some(&report), vec![], 1, &[]);
        assert!(items.iter().all(|i| i.rule != RuleId::RisingRam));
    }

    #[test]
    fn changed_trust_items_name_the_skill_or_config() {
        let (_entries, report) = fixture();
        let agent_id = report.agents[0].id.clone();
        let changed = [
            TrustChange {
                id: "skill:review".into(),
                name: "review".into(),
                kind: TrustKind::Skill,
                agent_id: Some(agent_id.clone()),
            },
            TrustChange {
                id: "mcp:claude".into(),
                name: ".claude.json".into(),
                kind: TrustKind::Mcp,
                agent_id: Some(agent_id),
            },
        ];
        let items = attention_with(None, Some(&report), vec![], 1, &changed);
        assert_eq!(
            items
                .iter()
                .filter(|i| i.rule == RuleId::TrustChanged)
                .count(),
            2
        );
        assert!(items.iter().any(|i| i.title.contains("review skill")));
        assert!(items
            .iter()
            .any(|i| i.title.contains(".claude.json MCP config")));
    }
}
