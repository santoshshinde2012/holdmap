//! Observed isolation boundary for an agent and its children.
//!
//! Labels are `host`, `seatbelt`, `container`, `microvm`, or `unknown`. A boundary is
//! reported only when the process tree or runtime metadata confirms it.

use crate::agents::Evidence;
use crate::model::ProcessInfo;
use serde::{Deserialize, Serialize};

/// Isolation boundary observed for a process tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IsolationBoundary {
    /// Ordinary host process; no sandbox wrapper or container runtime was seen.
    Host,
    /// macOS Seatbelt (`sandbox-exec`) or a comparable OS sandbox wrapper.
    Seatbelt,
    /// Docker, Podman, containerd, Apple `container`, Colima/Lima container.
    Container,
    /// A microVM: Docker Sandboxes `sbx`, Lima, Firecracker.
    Microvm,
    /// Metadata was missing, so the boundary cannot be confirmed.
    #[default]
    Unknown,
}

impl IsolationBoundary {
    /// Short label shared by every surface.
    pub fn label(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Seatbelt => "seatbelt",
            Self::Container => "container",
            Self::Microvm => "microvm",
            Self::Unknown => "unknown",
        }
    }
}

/// Isolation of one agent, with published host ports when a container runtime reports them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Isolation {
    /// Observed boundary.
    pub boundary: IsolationBoundary,
    /// How the boundary was established.
    pub evidence: Evidence,
    /// One sentence.
    pub summary: String,
    /// Host ports a sandbox or container publishes, when runtime metadata shows them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub published_ports: Vec<u16>,
}

impl Default for Isolation {
    fn default() -> Self {
        Self {
            boundary: IsolationBoundary::Unknown,
            evidence: Evidence::Unknown,
            summary: "Isolation boundary is unknown.".into(),
            published_ports: Vec::new(),
        }
    }
}

fn name_of(p: &ProcessInfo) -> String {
    crate::agents::catalog::norm(&p.name)
}

fn cmd_has(p: &ProcessInfo, needle: &str) -> bool {
    p.command().to_ascii_lowercase().contains(needle)
        || p.exe
            .as_ref()
            .is_some_and(|e| e.to_string_lossy().to_ascii_lowercase().contains(needle))
}

fn classify_one(p: &ProcessInfo) -> Option<(IsolationBoundary, &'static str)> {
    let n = name_of(p);
    if n == "sbx" || cmd_has(p, "/sbx") || cmd_has(p, "docker sandbox") {
        return Some((IsolationBoundary::Microvm, "Docker Sandboxes (sbx)"));
    }
    if n == "firecracker" || n.contains("firecracker") {
        return Some((IsolationBoundary::Microvm, "Firecracker"));
    }
    if n == "limactl" || n == "lima" || cmd_has(p, "/lima/") {
        return Some((IsolationBoundary::Microvm, "Lima"));
    }
    if n == "colima" {
        return Some((IsolationBoundary::Microvm, "Colima"));
    }
    if n == "sandbox-exec" {
        return Some((IsolationBoundary::Seatbelt, "macOS Seatbelt"));
    }
    if matches!(n.as_str(), "bwrap" | "bubblewrap") {
        return Some((IsolationBoundary::Seatbelt, "bubblewrap"));
    }
    if matches!(
        n.as_str(),
        "firejail" | "nsjail" | "codex-linux-sandbox" | "landlock"
    ) {
        return Some((IsolationBoundary::Seatbelt, "an OS sandbox"));
    }
    if n.starts_with("containerd-shim")
        || matches!(
            n.as_str(),
            "docker" | "dockerd" | "containerd" | "podman" | "container" | "nerdctl"
        )
        || cmd_has(p, "com.docker")
        || cmd_has(p, "/containerd")
    {
        return Some((IsolationBoundary::Container, "a container runtime"));
    }
    None
}

/// Classify an agent from its process, ancestors and children.
pub fn of_agent(
    root: &ProcessInfo,
    ancestors: &[&ProcessInfo],
    members: &[&ProcessInfo],
    published_ports: Vec<u16>,
) -> Isolation {
    if root.pid == 0 {
        return Isolation::default();
    }
    for p in ancestors
        .iter()
        .copied()
        .chain(std::iter::once(root))
        .chain(members.iter().copied())
    {
        if let Some((boundary, label)) = classify_one(p) {
            return Isolation {
                boundary,
                evidence: Evidence::Observed,
                summary: format!("Runs inside {label}."),
                published_ports,
            };
        }
    }
    if root.name.is_empty() && root.cmdline.is_empty() {
        return Isolation::default();
    }
    Isolation {
        boundary: IsolationBoundary::Host,
        evidence: Evidence::Observed,
        summary: "Runs on the host; no sandbox or container runtime was seen.".into(),
        published_ports,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn proc(name: &str, cmd: &[&str]) -> ProcessInfo {
        ProcessInfo {
            pid: 10,
            ppid: Some(1),
            name: name.into(),
            exe: Some(PathBuf::from(format!("/usr/bin/{name}"))),
            cmdline: cmd.iter().map(|s| (*s).to_string()).collect(),
            cwd: None,
            uid: Some(501),
            user: Some("dev".into()),
            start_time: 1,
            start_token: 1,
            memory_bytes: 1,
            cpu_percent: 0.0,
        }
    }

    #[test]
    fn labels_confirmed_boundaries_and_unknown_when_empty() {
        let host = proc("claude", &["claude"]);
        assert_eq!(
            of_agent(&host, &[], &[], vec![]).boundary,
            IsolationBoundary::Host
        );
        let seatbelt = proc("sandbox-exec", &["sandbox-exec", "claude"]);
        assert_eq!(
            of_agent(&host, &[&seatbelt], &[], vec![]).boundary,
            IsolationBoundary::Seatbelt
        );
        let sbx = proc("sbx", &["sbx", "run"]);
        assert_eq!(
            of_agent(&sbx, &[], &[], vec![3000]).boundary,
            IsolationBoundary::Microvm
        );
        let empty = ProcessInfo {
            name: String::new(),
            cmdline: vec![],
            pid: 0,
            ..host
        };
        assert_eq!(
            of_agent(&empty, &[], &[], vec![]).boundary,
            IsolationBoundary::Unknown
        );
    }
}
