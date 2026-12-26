//! Recent local change events: names, ports and times only.
//!
//! The desktop, CLI and MCP server share one file in holdmap's settings folder.
//! Command lines, environment values, file bodies and secrets are never stored.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Events kept on disk.
pub const MAX_EVENTS: usize = 200;
/// Events older than this are dropped (7 days).
pub const RETAIN_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const FILE_NAME: &str = "changes.json";

/// What kind of change this row records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    /// A listener opened, closed or conflicted.
    Port,
    /// An agent started or exited.
    Agent,
    /// A skill changed since it was trusted.
    Skill,
}

/// One change the user can review later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeEvent {
    /// Unix time in milliseconds.
    pub at_ms: u64,
    /// Port, agent or skill.
    pub kind: ChangeKind,
    /// Short sentence: a name, a port, or both.
    pub text: String,
    /// Port number when the change is about a listener.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// Display name when the change is about an agent or skill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Port entry id, when one is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_id: Option<String>,
    /// Agent id, when one is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}

fn retain(mut events: Vec<ChangeEvent>, now_ms: u64) -> Vec<ChangeEvent> {
    events.retain(|e| now_ms.saturating_sub(e.at_ms) <= RETAIN_MS);
    if events.len() > MAX_EVENTS {
        let drop = events.len() - MAX_EVENTS;
        events.drain(0..drop);
    }
    events
}

/// Read the kept change history, oldest first. A missing or unreadable file is empty.
pub fn load(dir: &Path) -> Vec<ChangeEvent> {
    let Ok(bytes) = fs::read(path(dir)) else {
        return Vec::new();
    };
    let events: Vec<ChangeEvent> = serde_json::from_slice(&bytes).unwrap_or_default();
    retain(events, crate::util::now_ms())
}

/// Newest events first, at most `limit`.
pub fn list(dir: &Path, limit: usize) -> Vec<ChangeEvent> {
    let mut events = load(dir);
    events.reverse();
    events.truncate(limit);
    events
}

/// Append one event and rewrite the file. Names, ports and times only.
pub fn append(dir: &Path, event: ChangeEvent) -> io::Result<()> {
    crate::util::create_private_dir(dir)?;
    let mut events = load(dir);
    events.push(event);
    let events = retain(events, crate::util::now_ms());
    let body = serde_json::to_vec(&events).map_err(io::Error::other)?;
    let dest = path(dir);
    let tmp = dir.join(format!(".{FILE_NAME}.{}.tmp", std::process::id()));
    fs::write(&tmp, body)?;
    fs::rename(&tmp, dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_names_ports_and_times_and_drops_old_rows() {
        let dir = tempfile::tempdir().unwrap();
        let now = crate::util::now_ms();
        append(
            dir.path(),
            ChangeEvent {
                at_ms: now.saturating_sub(RETAIN_MS + 1),
                kind: ChangeKind::Port,
                text: ":3000 opened · web".into(),
                port: Some(3000),
                name: Some("web".into()),
                entry_id: Some("tcp:3000".into()),
                agent_id: None,
            },
        )
        .unwrap();
        append(
            dir.path(),
            ChangeEvent {
                at_ms: now,
                kind: ChangeKind::Agent,
                text: "Cursor started".into(),
                port: None,
                name: Some("Cursor".into()),
                entry_id: None,
                agent_id: Some("agent:1".into()),
            },
        )
        .unwrap();
        let rows = list(dir.path(), 10);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name.as_deref(), Some("Cursor"));
        let raw = fs::read_to_string(path(dir.path())).unwrap();
        assert!(!raw.contains("command"));
        assert!(!raw.contains("TOKEN"));
    }
}
