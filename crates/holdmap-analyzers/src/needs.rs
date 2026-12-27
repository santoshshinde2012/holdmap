//! "Needs you" items from approved analyzers: one per agent with open medium-or-worse findings.

use crate::finding::{Finding, Severity, Subject};
use crate::service::{Insights, SeverityCounts};
use crate::{AnalyzerResult, FindingState};
use holdmap_core::agents::AgentsReport;
use holdmap_core::attention::{AttentionItem, RuleId, Target, Urgency};
use std::collections::HashSet;

/// One open finding with its subject.
pub struct AgentFinding<'a> {
    /// The finding.
    pub finding: &'a Finding,
    /// Its subject, when the result lists it.
    pub subject: &'a Subject,
    /// The result it came from.
    pub result: &'a AnalyzerResult,
}

/// Open findings about subjects that belong to `product`, most severe first, then by title.
pub fn agent_findings<'a>(insights: &'a Insights, product: &str) -> Vec<AgentFinding<'a>> {
    let mut out: Vec<AgentFinding<'a>> = Vec::new();
    for result in &insights.results {
        for finding in &result.findings {
            let Some(subject) = result.subjects.iter().find(|s| s.id == finding.subject) else {
                continue;
            };
            if !subject.agents.iter().any(|a| a == product) || finding.state != FindingState::Open {
                continue;
            }
            out.push(AgentFinding {
                finding,
                subject,
                result,
            });
        }
    }
    out.sort_by(|a, b| {
        b.finding
            .severity
            .cmp(&a.finding.severity)
            .then_with(|| a.finding.title.cmp(&b.finding.title))
    });
    out
}

/// "2 high, 1 medium" (at most `max` parts, then "…").
pub fn counts_text(c: &SeverityCounts, max: usize) -> String {
    let parts: Vec<String> = [
        (c.critical, "critical"),
        (c.high, "high"),
        (c.medium, "medium"),
        (c.low, "low"),
        (c.info, "info"),
    ]
    .iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, s)| format!("{n} {s}"))
    .collect();
    let mut text = parts
        .iter()
        .take(max)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if parts.len() > max {
        text.push_str(", …");
    }
    text
}

/// Display name for a bundled analyzer id; other ids are shown as they are.
pub fn analyzer_name(id: &str) -> &str {
    match id {
        "nvidia.skillspector" => "SkillSpector",
        "holdmap.osv" => "OSV lookup",
        "holdmap.unicode" => "Unicode check",
        other => other,
    }
}

/// One item per agent product with open medium-or-worse findings.
pub fn insight_items(insights: &Insights, report: &AgentsReport) -> Vec<AttentionItem> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for agent in &report.agents {
        if !seen.insert(agent.product.as_str()) {
            continue;
        }
        let all = agent_findings(insights, &agent.product);
        let Some(top) = all.iter().find(|f| f.finding.severity >= Severity::Medium) else {
            continue;
        };
        let counts = SeverityCounts::of(all.iter().map(|f| f.finding));
        let fix = top
            .finding
            .fix
            .as_deref()
            .filter(|f| !f.is_empty())
            .map(|f| format!(". {f}"))
            .unwrap_or_default();
        items.push(AttentionItem {
            id: format!("analyzer:{}", agent.product),
            rule: RuleId::Analyzer,
            severity: if top.finding.severity >= Severity::High {
                Urgency::High
            } else {
                Urgency::Medium
            },
            title: format!(
                "{}: {} found {} in {}",
                agent.name,
                analyzer_name(&top.finding.analyzer),
                counts_text(&counts, 2),
                top.subject.name
            ),
            detail: format!("{}{fix}", top.finding.title),
            target: Target::Agents {
                agent_id: agent.id.clone(),
            },
            stop: None,
        });
    }
    items
}

/// Skills and MCP configs that changed since they were last trusted. File bodies are hashed
/// and dropped; names only.
pub fn trust_changes(report: &AgentsReport) -> Vec<holdmap_core::attention::TrustChange> {
    let mut out = skill_changes(report);
    out.extend(mcp_changes(report));
    out
}

fn skill_changes(report: &AgentsReport) -> Vec<holdmap_core::attention::TrustChange> {
    let trust =
        crate::trust::SkillTrust::new(std::sync::Arc::new(crate::FileStore::open_default()));
    trust
        .report()
        .skills
        .into_iter()
        .filter(|s| s.state == crate::trust::TrustState::Changed)
        .map(|s| {
            let agent_id = report.agents.iter().find_map(|a| {
                s.subject
                    .agents
                    .iter()
                    .any(|p| p == &a.product)
                    .then(|| a.id.clone())
            });
            holdmap_core::attention::TrustChange {
                id: s.subject.id,
                name: s.subject.name,
                kind: holdmap_core::attention::TrustKind::Skill,
                agent_id,
            }
        })
        .collect()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
struct ConfigTrustFile {
    files: std::collections::BTreeMap<String, ConfigTrustRecord>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct ConfigTrustRecord {
    name: String,
    sha256: String,
    trusted_sha256: String,
}

fn mcp_changes(report: &AgentsReport) -> Vec<holdmap_core::attention::TrustChange> {
    let store = crate::FileStore::open_default();
    let path = store.dir().join("config-trust.json");
    let mut file: ConfigTrustFile = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut changed = Vec::new();
    let mut dirty = false;
    for agent in &report.agents {
        collect_mcp(
            agent.id.as_str(),
            &agent.capabilities.mcp_servers,
            &mut file,
            &mut changed,
            &mut dirty,
        );
    }
    for agent in &report.configured {
        collect_mcp(
            "",
            &agent.capabilities.mcp_servers,
            &mut file,
            &mut changed,
            &mut dirty,
        );
    }
    if dirty {
        if let Ok(bytes) = serde_json::to_vec_pretty(&file) {
            let _ = std::fs::create_dir_all(store.dir());
            let _ = std::fs::write(&path, bytes);
        }
    }
    changed
}

fn collect_mcp(
    agent_id: &str,
    servers: &[holdmap_core::agents::McpServerCapability],
    file: &mut ConfigTrustFile,
    changed: &mut Vec<holdmap_core::attention::TrustChange>,
    dirty: &mut bool,
) {
    let mut seen = std::collections::BTreeSet::new();
    for server in servers {
        let key = server.source_path.to_string_lossy().into_owned();
        if !seen.insert(key.clone()) {
            continue;
        }
        let Some(sha) = hash_file(&server.source_path) else {
            continue;
        };
        let name = server
            .source_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("MCP config")
            .to_string();
        match file.files.get_mut(&key) {
            None => {
                file.files.insert(
                    key,
                    ConfigTrustRecord {
                        name,
                        sha256: sha.clone(),
                        trusted_sha256: sha,
                    },
                );
                *dirty = true;
            }
            Some(record) => {
                if record.sha256 != sha {
                    record.sha256 = sha.clone();
                    *dirty = true;
                }
                if record.trusted_sha256 != sha {
                    changed.push(holdmap_core::attention::TrustChange {
                        id: format!("mcp:{name}"),
                        name: name.clone(),
                        kind: holdmap_core::attention::TrustKind::Mcp,
                        agent_id: (!agent_id.is_empty()).then(|| agent_id.to_string()),
                    });
                }
            }
        }
    }
}

fn hash_file(path: &std::path::Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return None;
    }
    if meta.len() > 1024 * 1024 {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    Some(hex::encode(Sha256::digest(&buf)))
}
