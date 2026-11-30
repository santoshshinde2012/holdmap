//! `list_skill_quality`: whether each discovered skill file would load, and whether it is good
//! or best. The instruction text is counted and then dropped. Results name skills, never paths.

use holdmap_core::agents::{
    assess, load_skill, metric_group, unreadable, AgentsReport, SkillCapability, SkillQuality,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;

pub(super) fn list(report: &AgentsReport, args: &Value) -> (String, Value) {
    let filter = args["name"].as_str().unwrap_or("").trim();
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for skill in inventory(report) {
        if !filter.is_empty()
            && skill.name != filter
            && skill.declared_name.as_deref() != Some(filter)
        {
            continue;
        }
        if !seen.insert(skill.source_path.clone()) {
            continue;
        }
        let quality = match load_skill(Path::new(&skill.source_path)) {
            Ok(load) => assess(&load),
            Err(_) => unreadable(),
        };
        rows.push((skill.name.clone(), quality));
    }
    let text = if rows.is_empty() {
        if filter.is_empty() {
            "No skills found.".to_string()
        } else {
            format!("No skill named {filter}.")
        }
    } else {
        rows.iter()
            .map(|(name, quality)| quality_text(name, quality))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let skills: Vec<Value> = rows
        .into_iter()
        .map(|(name, quality)| {
            json!({
                "name": name,
                "verdict": quality.verdict,
                "label": quality.label,
                "metrics": quality.metrics,
            })
        })
        .collect();
    (text, json!({ "skills": skills }))
}

fn inventory(report: &AgentsReport) -> impl Iterator<Item = &SkillCapability> {
    report
        .agents
        .iter()
        .flat_map(|agent| agent.capabilities.skills.iter())
        .chain(
            report
                .configured
                .iter()
                .flat_map(|agent| agent.capabilities.skills.iter()),
        )
}

fn quality_text(name: &str, quality: &SkillQuality) -> String {
    let mut lines = vec![format!("{name}: {}", quality.label)];
    let mut shown = "";
    for metric in quality
        .metrics
        .iter()
        .filter(|metric| metric.state == "fail")
    {
        let group = metric_group(&metric.id);
        if group != shown {
            lines.push(format!("  {group}"));
            shown = group;
        }
        lines.push(format!("    {}: {}", metric.label, metric.detail));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use holdmap_core::agents::AgentsReport;

    fn skill(id: &str, name: &str, path: &str) -> serde_json::Value {
        json!({
            "id": id,
            "name": name,
            "scope": "user",
            "source_path": path,
            "project_path": null,
            "evidence": "observed"
        })
    }

    #[test]
    fn a_skill_on_an_agent_that_is_not_running_names_the_change_and_hides_the_path() {
        let directory =
            std::env::temp_dir().join(format!("holdmap-quality-{}", std::process::id()));
        let folder = directory.join("review");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("SKILL.md");
        std::fs::write(
            &path,
            "---\nname: review\ndescription: Review a pull request for correctness, regressions and maintainability.\n---\n# Steps\nRead the diff.\n",
        )
        .unwrap();
        let missing = directory.join("missing").join("SKILL.md");
        let path_text = path.display().to_string();
        let missing_text = missing.display().to_string();
        let report = AgentsReport {
            configured: vec![
            serde_json::from_value(json!({
                "product": "cursor",
                "name": "Cursor",
                "capabilities": { "inspected": true, "skills": [
                    skill("cursor-review", "review", &path_text),
                    skill("cursor-missing", "gone", &missing_text)
                ] }
            }))
            .unwrap(),
            serde_json::from_value(json!({
                "product": "codex",
                "name": "Codex",
                "capabilities": { "inspected": true, "skills": [skill("codex-review", "review", &path_text)] }
            }))
            .unwrap(),
            ],
            ..AgentsReport::default()
        };
        let (text, data) = list(&report, &json!({}));
        let _ = std::fs::remove_dir_all(&directory);
        assert!(text.contains("review: Loads"), "{text}");
        assert!(text.contains("To be chosen"), "{text}");
        assert!(
            text.contains("When to use it: Add when to use it"),
            "{text}"
        );
        assert!(text.contains("To be best"), "{text}");
        assert!(text.contains("Example:"), "{text}");
        assert!(text.contains("gone: Won't load"), "{text}");
        assert!(text.contains("To load"), "{text}");
        assert!(text.contains("The skill file could not be read."), "{text}");
        assert!(!text.contains(&path_text), "{text}");
        assert!(!text.contains(&missing_text), "{text}");
        let skills = data["skills"].as_array().unwrap();
        assert_eq!(skills.len(), 2);
        assert!(skills
            .iter()
            .all(|row| row.get("id").is_none() && row.get("source_path").is_none()));
    }
}
