//! The reader's walk over the shared location registry.
//!
//! The census and this reader share one table per product
//! ([`crate::transparency::locations`]). Rows with a reader are parsed here, in three passes so
//! MCP definitions are collected before skill metadata can use up the shared read budget.

use super::{CapabilityScope, ConfigFormat, Inventory};
use crate::transparency::locations::{self, Homes, LocationSpec, Reader};
use crate::transparency::PlaceScope;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Mcp,
    Skills,
    Other,
}

impl Pass {
    fn takes(self, reader: Reader) -> bool {
        match reader {
            Reader::None => false,
            Reader::Mcp(_) => self == Self::Mcp,
            Reader::Skills => self == Self::Skills,
            Reader::Policy | Reader::Instructions(..) => self == Self::Other,
        }
    }
}

/// The reader's scope for a registry layer. Machine-wide layers read as account-wide.
pub(super) fn reader_scope(scope: PlaceScope) -> CapabilityScope {
    match scope {
        PlaceScope::Project | PlaceScope::Local => CapabilityScope::Project,
        _ => CapabilityScope::User,
    }
}

impl Inventory<'_> {
    /// Parse every readable registry row for this product: account rows, then each project.
    pub(super) fn read_registry(&mut self, homes: &Homes) {
        let specs = locations::readable(self.product, self.platform);
        let projects = self.projects.clone();
        for pass in [Pass::Mcp, Pass::Skills, Pass::Other] {
            for spec in specs.iter().filter(|spec| pass.takes(spec.reader)) {
                if !spec.per_project() {
                    self.read_spec(spec, homes, None);
                }
            }
            for project in &projects {
                for spec in specs.iter().filter(|spec| pass.takes(spec.reader)) {
                    if spec.per_project() {
                        self.read_spec(spec, homes, Some(project));
                    }
                }
            }
        }
    }

    fn read_spec(&mut self, spec: &LocationSpec, homes: &Homes, project: Option<&Path>) {
        let Some(path) = locations::resolve(spec, homes, project) else {
            return;
        };
        let scope = reader_scope(spec.scope);
        match spec.reader {
            Reader::None => {}
            Reader::Mcp(format) => self.config(&path, scope, project, format),
            Reader::Skills => self.skills(&path, scope, project, 0),
            Reader::Policy => self.policy_file(&path, scope),
            Reader::Instructions(kind, None) => self.memory_file(&path, kind, scope),
            Reader::Instructions(kind, Some(extension)) => {
                self.instruction_directory(&path, kind, extension, scope)
            }
        }
    }

    /// Documented plugin folders: one level of plugin directories, then a local mcp.json.
    /// Symlinks are not followed. File bodies are parsed only for MCP aliases.
    pub(super) fn read_plugin_mcp(&mut self) {
        let roots: &[(&str, &str)] = match self.product {
            "claude-code" => &[(".claude/plugins", "mcp.json")],
            "copilot-cli" => &[(".copilot/installed-plugins", "mcp-config.json")],
            "gemini" => &[
                (".gemini/extensions", "gemini-extension.json"),
                (".gemini/config/plugins", "mcp_config.json"),
            ],
            "agy" => &[(".gemini/config/plugins", "mcp_config.json")],
            _ => &[],
        };
        for (relative, file) in roots {
            let root = self.home.join(relative);
            let Ok(entries) = std::fs::read_dir(&root) else {
                continue;
            };
            for entry in entries.flatten().take(32) {
                if !self.bounded() {
                    return;
                }
                let path = entry.path();
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    continue;
                }
                let mcp = path.join(file);
                if mcp.is_file() {
                    self.config(
                        &mcp,
                        CapabilityScope::User,
                        None,
                        ConfigFormat::JsonMcpServers,
                    );
                }
                let alt = path.join(".mcp.json");
                if alt.is_file() {
                    self.config(
                        &alt,
                        CapabilityScope::User,
                        None,
                        ConfigFormat::JsonMcpServers,
                    );
                }
            }
        }
        if self.product == "copilot" {
            let profiles = if self.platform == "linux" {
                self.home.join(".config/Code/User/profiles")
            } else if self.platform == "macos" {
                self.home
                    .join("Library/Application Support/Code/User/profiles")
            } else {
                self.home.join("AppData/Roaming/Code/User/profiles")
            };
            if let Ok(entries) = std::fs::read_dir(profiles) {
                for entry in entries.flatten().take(16) {
                    let mcp = entry.path().join("mcp.json");
                    if mcp.is_file() {
                        self.config(&mcp, CapabilityScope::User, None, ConfigFormat::JsonServers);
                    }
                }
            }
        }
    }
}
