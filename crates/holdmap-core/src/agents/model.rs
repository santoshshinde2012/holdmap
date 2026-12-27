//! The agents report: each running AI coding agent with its processes, folders, ports, the
//! services it talks to and what the OS says about its access. Every fact carries its
//! [`Evidence`], so a surface can tell what was seen from what was inferred or is unknown.

use super::catalog::AgentKind;
use crate::model::{Exposure, ProjectInfo, Protocol};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Everything holdmap could see about the agents on this machine.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentsReport {
    /// Running agents, ordered by display name then PID.
    pub agents: Vec<Agent>,
    /// Platform name (`linux`, `macos`, `windows`).
    pub platform: String,
    /// When the underlying scan was taken (Unix epoch ms).
    pub taken_at_ms: u64,
    /// What holdmap can't see or deliberately doesn't read, for the whole report.
    pub limits: Vec<String>,
    /// Agents that aren't running but whose default configuration was readable (explicit
    /// capability inventory only). Empty otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub configured: Vec<ConfiguredAgent>,
    /// One memory breakdown per running agent, in the same order as [`Self::agents`].
    /// Empty for reports built before a collector ran (older saved JSON).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memory: Vec<crate::transparency::AgentMemoryReport>,
    /// Git worktrees grouped under their main repository.
    #[serde(
        default,
        skip_serializing_if = "crate::worktree::WorktreeReport::is_empty"
    )]
    pub worktrees: crate::worktree::WorktreeReport,
    /// MCP servers, subagents and sessions whose parent agent has exited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orphans: Vec<crate::orphan::OrphanGroup>,
    /// Remote MCP posture and supply-chain launch facts (config metadata only).
    #[serde(
        default,
        skip_serializing_if = "crate::inventory::InventoryWatch::is_empty"
    )]
    pub inventory: crate::inventory::InventoryWatch,
}

impl AgentsReport {
    /// Drop running agents that do not match `query`, and the memory rows that belong to them.
    pub fn retain_matching(&mut self, query: &str) {
        self.agents.retain(|agent| agent.matches(query));
        let ids: std::collections::HashSet<&str> =
            self.agents.iter().map(|agent| agent.id.as_str()).collect();
        self.memory
            .retain(|memory| ids.contains(memory.agent_id.as_str()));
    }

    /// An agent's memory as text: its size, or `unknown` when none of its processes gave a
    /// reading (another account's process, for example), so a zero is never shown as a size.
    pub fn memory_text(&self, agent: &Agent) -> String {
        match self.memory.iter().find(|row| row.agent_id == agent.id) {
            Some(memory) => memory.headline_text(),
            None => crate::util::human_bytes(agent.memory_bytes),
        }
    }
}

/// An agent that isn't running, known only from its default configuration locations.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ConfiguredAgent {
    /// Catalog id, e.g. `claude-code`.
    pub product: String,
    /// Display name.
    pub name: String,
    /// What its default configuration declares (never values or instruction bodies).
    pub capabilities: super::AgentCapabilities,
}

/// How a fact was established.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// Read directly from the OS (process table, sockets) or a file's exact contents.
    Observed,
    /// Derived from observed facts (a folder name decoded back into a path).
    Inferred,
    /// Not knowable without reading something holdmap doesn't read.
    Unknown,
}

/// One running agent: a product's top-level process and everything started under it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    /// Stable id: `agent:<pid>`.
    pub id: String,
    /// Catalog id, e.g. `claude-code`.
    pub product: String,
    /// Display name, e.g. "Claude Code".
    pub name: String,
    /// Who makes it.
    pub vendor: String,
    /// Terminal agent, AI editor, desktop app…
    pub kind: AgentKind,
    /// The agent's top-level process.
    pub pid: u32,
    /// Its process name.
    pub process_name: String,
    /// Its command line, secrets hidden.
    pub command: String,
    /// Start time (Unix seconds).
    pub started_at: u64,
    /// The agent this one was started from (Claude Code in Cursor's terminal), if any.
    pub parent: Option<String>,
    /// Resident memory of the agent and everything under it.
    pub memory_bytes: u64,
    /// CPU (percent of one core) of the agent and everything under it.
    pub cpu_percent: f32,
    /// Why the CPU total is unknown: the OS refused every one of its processes' CPU time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_unknown: Option<String>,
    /// Its processes: the agent, what it started, then its product helpers.
    pub processes: Vec<AgentProcess>,
    /// Processes not listed.
    pub more_processes: usize,
    /// Every owned PID, including processes omitted from the display list.
    #[serde(default)]
    pub process_ids: Vec<u32>,
    /// Running child tools, including likely MCP servers without a listening port.
    #[serde(default)]
    pub tools: Vec<AgentTool>,
    /// Tools not listed.
    #[serde(default)]
    pub more_tools: usize,
    /// Explicitly requested configuration/skill inventory, separate from runtime tools.
    #[serde(default)]
    pub capabilities: super::AgentCapabilities,
    /// Folders it works in.
    pub folders: Vec<AgentFolder>,
    /// Observed working folders not listed.
    #[serde(default)]
    pub more_folders: usize,
    /// Listening sockets held by the agent or anything it started.
    pub ports: Vec<AgentPort>,
    /// Live connections from the agent's processes, grouped by what they reach.
    pub links: Vec<AgentLink>,
    /// Link groups not listed.
    pub more_links: usize,
    /// Who it runs as and what the OS says about its reach.
    pub access: AgentAccess,
    /// Git worktree this agent is working in, from git metadata only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<crate::worktree::WorktreeRef>,
    /// Observed isolation boundary (`host`, `seatbelt`, `container`, `microvm`, `unknown`).
    #[serde(default)]
    pub isolation: crate::isolation::Isolation,
    /// OpenCode (or similar) local HTTP port, when the process tree and listeners confirm it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_http_port: Option<u16>,
}

/// What a process is to its agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessRole {
    /// The agent's top-level process.
    Agent,
    /// Part of the same product (an Electron helper, a language server).
    Helper,
    /// Started by the agent or its terminal: shells, dev servers, tools, MCP servers.
    Child,
}

/// One process of an agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentProcess {
    /// PID.
    pub pid: u32,
    /// Parent PID.
    pub ppid: Option<u32>,
    /// Process name.
    pub name: String,
    /// Command line, secrets hidden.
    pub command: String,
    /// Agent, helper or child.
    pub role: ProcessRole,
    /// Working directory, when visible.
    pub cwd: Option<PathBuf>,
    /// Resident memory.
    pub memory_bytes: u64,
    /// CPU percent of one core.
    pub cpu_percent: f32,
    /// Why the CPU reading is unknown (the OS refused it); `None` when it was measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_unknown: Option<String>,
}

/// What a running child process appears to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    /// A likely Model Context Protocol server, inferred from its executable or package.
    McpServer,
    /// A process holding a recognised development server listener.
    DevServer,
    /// A command shell.
    Shell,
    /// Another command started under the agent.
    Command,
}

impl ToolKind {
    /// Short human label.
    pub fn label(self) -> &'static str {
        match self {
            Self::McpServer => "MCP server",
            Self::DevServer => "dev server",
            Self::Shell => "shell",
            Self::Command => "command",
        }
    }
}

/// A running tool process owned by an agent; this does not establish any tool invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentTool {
    /// Process ID.
    pub pid: u32,
    /// Parent process ID.
    pub ppid: Option<u32>,
    /// Executable name or recognised MCP package identifier.
    pub name: String,
    /// The process's apparent purpose.
    pub kind: ToolKind,
    /// Command line, secrets hidden.
    pub command: String,
    /// Working directory, when visible.
    pub cwd: Option<PathBuf>,
    /// How the purpose was established; MCP signatures are inferred.
    pub evidence: Evidence,
    /// Listening port numbers held by this process.
    pub ports: Vec<u16>,
    /// Resident memory.
    pub memory_bytes: u64,
    /// CPU percent of one core.
    pub cpu_percent: f32,
    /// Why the CPU reading is unknown (the OS refused it); `None` when it was measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_unknown: Option<String>,
}

impl Agent {
    /// A measured CPU percentage, or an explicit unknown with the reason it is unavailable.
    pub fn cpu_text(&self) -> String {
        match &self.cpu_unknown {
            Some(reason) => format!("CPU unknown ({reason})"),
            None => format!("{:.1}% CPU", self.cpu_percent),
        }
    }

    /// Match identity, owned PID, folder, tool/capability names or retained skill purpose,
    /// without searching command lines or raw configuration values.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let pid = query.strip_prefix("pid:").unwrap_or(&query).parse::<u32>();
        if let Ok(pid) = pid {
            return pid == self.pid
                || self.process_ids.contains(&pid)
                || self.processes.iter().any(|p| p.pid == pid)
                || self.tools.iter().any(|tool| tool.pid == pid);
        }
        [
            &self.id,
            &self.product,
            &self.name,
            &self.vendor,
            &self.process_name,
        ]
        .into_iter()
        .any(|value| value.to_lowercase().contains(&query))
            || self.folders.iter().any(|folder| {
                folder.label.to_lowercase().contains(&query)
                    || folder
                        .path
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&query)
            })
            || self
                .tools
                .iter()
                .any(|tool| tool.name.to_lowercase().contains(&query))
            || self
                .capabilities
                .mcp_servers
                .iter()
                .any(|server| server.name.to_lowercase().contains(&query))
            || self.capabilities.skills.iter().any(|skill| {
                [
                    &Some(skill.name.as_str()),
                    &skill.declared_name.as_deref(),
                    &skill.description.as_deref(),
                ]
                .into_iter()
                .flatten()
                .any(|value| value.to_lowercase().contains(&query))
            })
    }
}

/// Where a folder came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderSource {
    /// The agent's own working directory.
    Agent,
    /// The working directory of something the agent started.
    Child,
    /// A project the product lists as recent or open in its own state files.
    Recent,
}

/// A folder an agent works in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentFolder {
    /// Absolute path.
    pub path: PathBuf,
    /// Project name, or the folder's own name.
    pub label: String,
    /// The project there, when holdmap could look (see `note`).
    pub project: Option<ProjectInfo>,
    /// Working directory or recent project.
    pub source: FolderSource,
    /// Observed (a working directory, an exact path in a state file) or inferred.
    pub evidence: Evidence,
    /// Processes working there.
    pub pids: Vec<u32>,
    /// The privacy-protected area this is in (macOS: "Documents", "Desktop"…).
    pub privacy_area: Option<String>,
    /// Caveat, e.g. why the project wasn't inspected.
    pub note: Option<String>,
}

/// What a listening port is to its agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortRole {
    /// Held by the agent itself or one of its helpers (an IDE server, an auth callback, an
    /// editor extension's service).
    Agent,
    /// A dev server the agent started.
    DevServer,
    /// Any other service the agent started (an MCP server, a database).
    Service,
}

/// A listening socket of an agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentPort {
    /// The port entry's id (links to the port list and details).
    pub entry_id: String,
    /// Port number.
    pub port: u16,
    /// TCP or UDP.
    pub protocol: Protocol,
    /// Loopback, all interfaces or a specific address.
    pub exposure: Exposure,
    /// Holder PID.
    pub pid: Option<u32>,
    /// Holder process name.
    pub process: Option<String>,
    /// The entry's label ("shop-web (Vite)").
    pub label: String,
    /// Agent-owned, dev server or other service.
    pub role: PortRole,
    /// Project name, when known.
    pub project: Option<String>,
    /// Framework name, when known.
    pub framework: Option<String>,
}

/// Local service or remote host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// A listener on this machine (a database, another app's server).
    Local,
    /// A host elsewhere, by IP address.
    Remote,
}

/// Live TCP connections from an agent's processes to one service or host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentLink {
    /// Stable id: `local:<entry id>` or `remote:<ip:port>`.
    pub id: String,
    /// Local service or remote host.
    pub kind: LinkKind,
    /// Display name: the local service's label, or the remote endpoint.
    pub label: String,
    /// `ip:port` of the far end.
    pub address: String,
    /// Port of the far end.
    pub port: u16,
    /// Open connections.
    pub connections: usize,
    /// The local listener's entry id.
    pub entry_id: Option<String>,
    /// The local listener's process.
    pub process: Option<String>,
    /// Its PID.
    pub pid: Option<u32>,
    /// What the port usually carries ("HTTPS", "PostgreSQL"), a hint, not a probe.
    pub service: Option<String>,
}

/// How much reach a fact points to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessLevel {
    /// Narrower than the user's own rights (sandboxed, plan-only).
    Restricted,
    /// The user's own rights.
    Standard,
    /// Wider than usual (root, auto-approve, sandbox bypassed, reachable from the network).
    Elevated,
    /// Can't tell.
    Unknown,
}

/// Which part of an agent's access a fact is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessTopic {
    /// The account it runs as.
    User,
    /// OS-level sandboxing of the commands it runs.
    Sandbox,
    /// Whether it asks before running commands or editing files.
    Approvals,
    /// Listening sockets and their exposure.
    Network,
    /// OS privacy-protected folders (macOS TCC).
    Privacy,
}

/// One statement about an agent's access, with how it was established.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccessFact {
    /// What it's about.
    pub topic: AccessTopic,
    /// How much reach it points to.
    pub level: AccessLevel,
    /// One plain sentence.
    pub summary: String,
    /// Seen, inferred or unknown.
    pub evidence: Evidence,
}

/// Who an agent runs as and what the OS says about its reach.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentAccess {
    /// User name.
    pub user: Option<String>,
    /// Numeric uid (Unix).
    pub uid: Option<u32>,
    /// Runs as root / uid 0.
    pub root: bool,
    /// Runs as the same user as holdmap.
    pub mine: bool,
    /// One fact per topic, in [`AccessTopic`] order.
    pub facts: Vec<AccessFact>,
}

impl AgentAccess {
    /// The fact about `topic`.
    pub fn fact(&self, topic: AccessTopic) -> Option<&AccessFact> {
        self.facts.iter().find(|f| f.topic == topic)
    }
}

impl Agent {
    /// Listening ports this agent started that are safe candidates to stop: its own IDE /
    /// auth callbacks stay listed as [`PortRole::Agent`] and are skipped; only the tools and
    /// apps it launched ([`PortRole::DevServer`] / [`PortRole::Service`]) are returned.
    pub fn stoppable_ports(&self) -> impl Iterator<Item = &AgentPort> {
        self.ports
            .iter()
            .filter(|p| matches!(p.role, PortRole::DevServer | PortRole::Service))
    }

    /// Absolute folder paths this agent is known to work in (working dirs and recent projects).
    pub fn known_folders(&self) -> impl Iterator<Item = &PathBuf> {
        self.folders.iter().map(|f| &f.path)
    }
}
