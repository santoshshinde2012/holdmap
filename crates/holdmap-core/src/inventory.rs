//! MCP inventory posture: remote endpoints and supply-chain launch facts.
//!
//! Config metadata only. No network request is made to a remote MCP endpoint, and no MCP
//! server is started. Header and environment values are never retained.

use crate::agents::{AgentsReport, McpServerCapability, McpTransport};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// HTTPS vs plain HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteScheme {
    /// `https://`
    Https,
    /// `http://`
    Http,
    /// Scheme could not be confirmed.
    Unknown,
}

/// Localhost vs a remote host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteLocality {
    /// Loopback host.
    Localhost,
    /// Any other host.
    Remote,
    /// Host could not be confirmed.
    Unknown,
}

/// Whether auth metadata is present. Names/presence only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthPosture {
    /// An Authorization header name or OAuth field name is configured.
    Configured,
    /// Remote server with no auth field names.
    None,
    /// Not enough metadata.
    Unknown,
}

/// Posture of one remote MCP definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemotePosture {
    /// Server alias.
    #[serde(default)]
    pub name: String,
    /// Agent product id.
    #[serde(default)]
    pub agent: String,
    /// Config path.
    #[serde(default)]
    pub source_path: String,
    /// Host (and port), never a path or credential.
    #[serde(default)]
    pub host: String,
    /// Scheme.
    #[serde(default = "unknown_scheme")]
    pub scheme: RemoteScheme,
    /// Locality.
    #[serde(default = "unknown_locality")]
    pub locality: RemoteLocality,
    /// Declared transport.
    #[serde(default = "unknown_transport")]
    pub transport: McpTransport,
    /// True for legacy HTTP+SSE.
    #[serde(default)]
    pub legacy_sse: bool,
    /// Auth presence.
    #[serde(default = "unknown_auth")]
    pub auth: AuthPosture,
    /// Same host configured on more than one agent.
    #[serde(default)]
    pub duplicate: bool,
}

fn unknown_scheme() -> RemoteScheme {
    RemoteScheme::Unknown
}
fn unknown_locality() -> RemoteLocality {
    RemoteLocality::Unknown
}
fn unknown_transport() -> McpTransport {
    McpTransport::Unknown
}
fn unknown_auth() -> AuthPosture {
    AuthPosture::Unknown
}

/// One launched package or image and every agent/config that references it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchWatch {
    /// Package, image or executable name.
    pub package: String,
    /// Runner label (`npx`, `uvx`, `docker`…).
    pub runner: String,
    /// Exact version or digest named.
    pub pinned: Option<bool>,
    /// Unpinned npx/uvx, or a `:latest` image tag.
    pub exposure: Option<String>,
    /// Who launches this: `agent · config path`.
    pub launchers: Vec<String>,
}

/// Combined inventory watch attached to an agents report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryWatch {
    /// Remote MCP servers.
    #[serde(default)]
    pub remote: Vec<RemotePosture>,
    /// Supply-chain launch facts.
    #[serde(default)]
    pub launches: Vec<LaunchWatch>,
}

impl InventoryWatch {
    /// True when nothing was inventoried.
    pub fn is_empty(&self) -> bool {
        self.remote.is_empty() && self.launches.is_empty()
    }
}

fn host_only(host: &str) -> &str {
    host.rsplit_once(':')
        .filter(|(h, port)| !h.contains(']') && port.chars().all(|c| c.is_ascii_digit()))
        .map(|(h, _)| h)
        .unwrap_or(host)
        .trim_matches(|c| c == '[' || c == ']')
}

fn locality_of(host: &str) -> RemoteLocality {
    let h = host_only(host).to_ascii_lowercase();
    if h.is_empty() {
        RemoteLocality::Unknown
    } else if h == "localhost" || h == "127.0.0.1" || h == "::1" || h.starts_with("127.") {
        RemoteLocality::Localhost
    } else {
        RemoteLocality::Remote
    }
}

fn auth_of(server: &McpServerCapability) -> AuthPosture {
    let header = server
        .header_names
        .iter()
        .any(|n| n.eq_ignore_ascii_case("authorization"));
    let oauth = server.env_names.iter().any(|n| {
        let u = n.to_ascii_uppercase();
        u.contains("OAUTH") || u.contains("TOKEN") || u == "AUTHORIZATION"
    }) || server.auth_fields.iter().any(|n| {
        let u = n.to_ascii_lowercase();
        u.contains("oauth") || u.contains("auth") || u.contains("bearer")
    });
    if header || oauth {
        AuthPosture::Configured
    } else if server.remote_host.is_some() {
        AuthPosture::None
    } else {
        AuthPosture::Unknown
    }
}

fn latest_tag(package: &str) -> bool {
    package.ends_with(":latest") || package.ends_with(":LATEST")
}

/// Build the inventory watch from configured MCP servers.
pub fn watch(report: &AgentsReport) -> InventoryWatch {
    let mut remote = Vec::new();
    let mut launches: BTreeMap<String, LaunchWatch> = BTreeMap::new();
    let mut hosts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    let mut consider = |agent: &str, server: &McpServerCapability| {
        if let Some(host) = &server.remote_host {
            hosts
                .entry(host.clone())
                .or_default()
                .insert(agent.to_string());
            remote.push(RemotePosture {
                name: server.name.clone(),
                agent: agent.to_string(),
                source_path: server.source_path.to_string_lossy().into_owned(),
                host: host.clone(),
                scheme: server.remote_scheme.unwrap_or(RemoteScheme::Unknown),
                locality: locality_of(host),
                transport: server.transport,
                legacy_sse: server.transport == McpTransport::Sse,
                auth: auth_of(server),
                duplicate: false,
            });
        }
        if let Some(launch) = &server.launch {
            let Some(package) = launch.package.clone() else {
                return;
            };
            let key = format!("{}:{package}", launch.runner.label());
            let exposure = if launch.pinned == Some(false) && launch.runner.fetches() {
                Some(if latest_tag(&package) {
                    ":latest image tag".into()
                } else {
                    "unpinned launch".into()
                })
            } else if latest_tag(&package) {
                Some(":latest image tag".into())
            } else {
                None
            };
            let entry = launches.entry(key).or_insert(LaunchWatch {
                package: package.clone(),
                runner: launch.runner.label().into(),
                pinned: launch.pinned,
                exposure,
                launchers: Vec::new(),
            });
            let who = format!("{agent} · {}", server.source_path.to_string_lossy());
            if !entry.launchers.contains(&who) {
                entry.launchers.push(who);
            }
        }
    };

    for agent in &report.agents {
        for server in &agent.capabilities.mcp_servers {
            consider(&agent.product, server);
        }
    }
    for configured in &report.configured {
        for server in &configured.capabilities.mcp_servers {
            consider(&configured.product, server);
        }
    }

    for row in &mut remote {
        row.duplicate = hosts.get(&row.host).is_some_and(|agents| agents.len() > 1);
    }
    remote.sort_by(|a, b| (&a.host, &a.agent, &a.name).cmp(&(&b.host, &b.agent, &b.name)));

    InventoryWatch {
        remote,
        launches: launches.into_values().collect(),
    }
}

/// Parse scheme from a configured URL without retaining the path.
pub fn scheme_of(url: &str) -> RemoteScheme {
    if url.starts_with("https://") {
        RemoteScheme::Https
    } else if url.starts_with("http://") {
        RemoteScheme::Http
    } else {
        RemoteScheme::Unknown
    }
}
