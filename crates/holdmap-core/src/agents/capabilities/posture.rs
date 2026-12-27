//! Repo-scoped agent posture from bounded structural keys.
//!
//! Values, hook command bodies, prompts and secrets are never retained. Symlinks, oversized
//! files and unreadable locations stay unknown through the shared inventory reader.

use super::{CapabilityScope, Inventory};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_SIGNALS: usize = 32;
const MAX_NAMES: usize = 16;

/// One discrete posture fact. Names and counts only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostureSignal {
    /// `hooks`, `mcp_auto_approve`, `endpoint_override` or `auto_approve`.
    pub kind: String,
    /// Account, project or local.
    pub scope: CapabilityScope,
    /// Settings or MCP file.
    pub source_path: PathBuf,
    /// Event names, setting keys or rule labels. Never command bodies or secret values.
    #[serde(default)]
    pub names: Vec<String>,
    /// How many matching keys or events were seen.
    #[serde(default)]
    pub count: usize,
    /// True when the file lives in an observed project folder.
    #[serde(default)]
    pub repo_override: bool,
}

const ENDPOINT_KEYS: &[&str] = &[
    "ANTHROPIC_BASE_URL",
    "OPENAI_BASE_URL",
    "GEMINI_BASE_URL",
    "GOOGLE_GEMINI_BASE_URL",
    "XAI_BASE_URL",
    "OPENROUTER_BASE_URL",
];

const AUTO_APPROVE_KEYS: &[&str] = &[
    "enableAllProjectMcpServers",
    "enabledMcpjsonServers",
    "chat.tools.autoApprove",
    "bypassPermissions",
];

impl Inventory<'_> {
    /// Inspect extra repo-scoped files that the MCP reader may not already parse.
    pub(super) fn posture_projects(&mut self) {
        let projects = self.projects.clone();
        for project in projects {
            for relative in [
                ".claude/settings.json",
                ".claude/settings.local.json",
                ".vscode/settings.json",
                ".mcp.json",
                ".cursor/mcp.json",
                ".copilot/mcp-config.json",
            ] {
                let path = project.join(relative);
                self.posture_file(&path, CapabilityScope::Project);
            }
        }
    }

    fn posture_file(&mut self, path: &Path, scope: CapabilityScope) {
        if self.out.posture.len() >= MAX_SIGNALS {
            return;
        }
        let Some(value) = self.read_json(path) else {
            return;
        };
        self.inspect_posture(&value, scope, path);
    }

    /// Project posture from an already parsed JSON object.
    pub(super) fn inspect_posture(
        &mut self,
        value: &serde_json::Value,
        scope: CapabilityScope,
        path: &Path,
    ) {
        let repo = matches!(scope, CapabilityScope::Project | CapabilityScope::Local);
        if let Some(hooks) = value.get("hooks").and_then(serde_json::Value::as_object) {
            let mut names: Vec<String> = hooks.keys().take(MAX_NAMES).cloned().collect();
            names.sort();
            self.push_signal(PostureSignal {
                kind: "hooks".into(),
                scope,
                source_path: path.to_owned(),
                count: hooks.len(),
                names,
                repo_override: repo,
            });
        }
        if value
            .get("enableAllProjectMcpServers")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            self.push_signal(PostureSignal {
                kind: "mcp_auto_approve".into(),
                scope,
                source_path: path.to_owned(),
                names: vec!["enableAllProjectMcpServers".into()],
                count: 1,
                repo_override: repo,
            });
        }
        if let Some(list) = value
            .get("enabledMcpjsonServers")
            .and_then(serde_json::Value::as_array)
        {
            if !list.is_empty() {
                self.push_signal(PostureSignal {
                    kind: "mcp_auto_approve".into(),
                    scope,
                    source_path: path.to_owned(),
                    names: vec!["enabledMcpjsonServers".into()],
                    count: list.len(),
                    repo_override: repo,
                });
            }
        }
        if value
            .pointer("/chat/tools/autoApprove")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
            || value
                .get("chat.tools.autoApprove")
                .and_then(serde_json::Value::as_bool)
                == Some(true)
        {
            self.push_signal(PostureSignal {
                kind: "auto_approve".into(),
                scope,
                source_path: path.to_owned(),
                names: vec!["chat.tools.autoApprove".into()],
                count: 1,
                repo_override: repo,
            });
        }
        if value
            .pointer("/permissions/defaultMode")
            .and_then(serde_json::Value::as_str)
            == Some("bypassPermissions")
        {
            self.push_signal(PostureSignal {
                kind: "auto_approve".into(),
                scope,
                source_path: path.to_owned(),
                names: vec!["permissions.defaultMode".into()],
                count: 1,
                repo_override: repo,
            });
        }
        if let Some(allow) = value
            .pointer("/permissions/allow")
            .and_then(serde_json::Value::as_array)
        {
            let broad = allow.iter().any(|rule| {
                rule.as_str()
                    .is_some_and(|text| text == "Bash(*)" || text == "Bash(*:*)")
            });
            if broad {
                self.push_signal(PostureSignal {
                    kind: "auto_approve".into(),
                    scope,
                    source_path: path.to_owned(),
                    names: vec!["Bash(*)".into()],
                    count: 1,
                    repo_override: repo,
                });
            }
        }
        let mut endpoint_names = Vec::new();
        if let Some(env) = value.get("env").and_then(serde_json::Value::as_object) {
            for key in env.keys() {
                if ENDPOINT_KEYS
                    .iter()
                    .any(|want| key.eq_ignore_ascii_case(want))
                    || key.to_ascii_uppercase().ends_with("_BASE_URL")
                {
                    endpoint_names.push(key.clone());
                }
            }
        }
        for key in ENDPOINT_KEYS {
            if value.get(*key).is_some() {
                endpoint_names.push((*key).to_string());
            }
        }
        if !endpoint_names.is_empty() {
            endpoint_names.sort();
            endpoint_names.dedup();
            let count = endpoint_names.len();
            endpoint_names.truncate(MAX_NAMES);
            self.push_signal(PostureSignal {
                kind: "endpoint_override".into(),
                scope,
                source_path: path.to_owned(),
                names: endpoint_names,
                count,
                repo_override: repo,
            });
        }
        let _ = AUTO_APPROVE_KEYS;
    }

    fn push_signal(&mut self, signal: PostureSignal) {
        if self.out.posture.len() >= MAX_SIGNALS {
            self.out
                .limit("Posture signals are limited to 32 per agent context.");
            return;
        }
        if !self.out.posture.contains(&signal) {
            self.out.posture.push(signal);
        }
    }
}
