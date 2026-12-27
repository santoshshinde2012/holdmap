//! Built-in Unicode smuggling check. Reads staged skill and instruction files only after
//! the user approves the analyzer. Findings keep path, line, character class and count.

use crate::cli_runner::{stage, StagingLimits};
use crate::finding::Subject;
use crate::input::AnalyzerInput;
use crate::manifest::AnalyzerManifest;
use crate::runner::{AnalyzerRunner, RawOutput, RunContext, RunError};
use serde_json::json;
use std::fs;
use std::path::Path;

const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_FINDINGS: usize = 200;
const INSTRUCTION_NAMES: &[&str] = &[
    "SKILL.md",
    "CLAUDE.md",
    "AGENTS.md",
    ".cursorrules",
    "copilot-instructions.md",
    "AGENT.md",
    "RULES.md",
];

/// Runs the built-in Unicode check.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnicodeRunner;

impl AnalyzerRunner for UnicodeRunner {
    fn run(
        &self,
        _: &AnalyzerManifest,
        input: &AnalyzerInput,
        _: &RunContext,
    ) -> Result<Vec<RawOutput>, RunError> {
        let mut out = Vec::new();
        for subject in &input.subjects {
            let Some(dir) = subject.dir.as_deref() else {
                continue;
            };
            out.push(scan_subject(&subject.subject, dir));
        }
        Ok(out)
    }
}

fn scan_subject(subject: &Subject, dir: &Path) -> RawOutput {
    let staging = tempfile::tempdir();
    let Ok(work) = staging else {
        return failed(subject, "Could not create a private staging folder.");
    };
    let staged = work.path().join("subject");
    let staged_info = match stage(dir, &staged, StagingLimits::default()) {
        Ok(info) => info,
        Err(_) => return failed(subject, "The folder could not be read."),
    };
    let mut findings = Vec::new();
    let mut notes = Vec::new();
    if staged_info.links_left_out > 0 {
        notes.push(crate::cli_runner::links_note(staged_info.links_left_out));
    }
    walk(&staged, &staged, &mut findings);
    findings.truncate(MAX_FINDINGS);
    RawOutput {
        subjects: vec![subject.clone()],
        exit_code: Some(0),
        bytes: json!({ "findings": findings }).to_string().into_bytes(),
        notes,
        failed: false,
        tool: None,
        nothing_to_check: false,
    }
}

fn failed(subject: &Subject, note: &str) -> RawOutput {
    RawOutput {
        subjects: vec![subject.clone()],
        exit_code: None,
        bytes: Vec::new(),
        notes: vec![note.into()],
        failed: true,
        tool: None,
        nothing_to_check: false,
    }
}

fn walk(root: &Path, dir: &Path, findings: &mut Vec<serde_json::Value>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if findings.len() >= MAX_FINDINGS {
            return;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk(root, &path, findings);
            continue;
        }
        if !meta.is_file() || !is_instruction(&path) {
            continue;
        }
        if meta.len() as usize > MAX_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        scan_text(&relative, text, findings);
    }
}

fn is_instruction(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            INSTRUCTION_NAMES
                .iter()
                .any(|want| name.eq_ignore_ascii_case(want))
                || name.ends_with(".md")
        })
}

fn scan_text(file: &str, text: &str, findings: &mut Vec<serde_json::Value>) {
    for (index, line) in text.lines().enumerate() {
        let mut tag = 0usize;
        let mut bidi = 0usize;
        let mut hidden = 0usize;
        let chars: Vec<char> = line.chars().collect();
        for (i, ch) in chars.iter().copied().enumerate() {
            let cp = ch as u32;
            if (0xE0000..=0xE007F).contains(&cp) {
                tag += 1;
            } else if matches!(cp, 0x202A..=0x202E | 0x2066..=0x2069 | 0x200E | 0x200F | 0x061C) {
                bidi += 1;
            } else if (0xE0100..=0xE01EF).contains(&cp)
                || (cp == 0xFEFF && !(index == 0 && i == 0))
                || ((0x200B..=0x200D).contains(&cp) && !valid_zwj(&chars, i))
            {
                hidden += 1;
            }
        }
        push(findings, file, index + 1, "unicode-tag", tag);
        push(findings, file, index + 1, "bidi-control", bidi);
        push(findings, file, index + 1, "zero-width", hidden);
    }
}

fn valid_zwj(chars: &[char], index: usize) -> bool {
    if chars[index] as u32 != 0x200D {
        return false;
    }
    let prev = index.checked_sub(1).and_then(|i| chars.get(i)).copied();
    let next = chars.get(index + 1).copied();
    matches!((prev, next), (Some(a), Some(b)) if is_emojiish(a) && is_emojiish(b))
}

fn is_emojiish(ch: char) -> bool {
    let cp = ch as u32;
    (0x1F300..=0x1FAFF).contains(&cp)
        || (0x2600..=0x27BF).contains(&cp)
        || (0x1F1E6..=0x1F1FF).contains(&cp)
        || cp == 0xFE0F
}

fn push(findings: &mut Vec<serde_json::Value>, file: &str, line: usize, class: &str, count: usize) {
    if count == 0 || findings.len() >= MAX_FINDINGS {
        return;
    }
    findings.push(json!({
        "rule_id": format!("unicode.{class}"),
        "category": "unicode-smuggling",
        "severity": "high",
        "title": format!("{class} characters in instruction text"),
        "fix": "Remove hidden Unicode controls from the instruction file.",
        "location": { "file": file, "line": line },
        "fingerprint": format!("{file}:{line}:{class}:{count}"),
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::SubjectKind;
    use crate::input::InputSubject;
    use std::path::PathBuf;

    fn run_on(dir: &Path) -> RawOutput {
        UnicodeRunner
            .run(
                &AnalyzerManifest::parse_bundled(include_str!("../manifests/holdmap.unicode.toml"))
                    .unwrap(),
                &AnalyzerInput {
                    subjects: vec![InputSubject {
                        subject: Subject {
                            id: "skill:a".into(),
                            kind: SubjectKind::Skill,
                            name: "a".into(),
                            agents: vec![],
                            dir: None,
                            scope: None,
                        },
                        dir: Some(dir.to_path_buf()),
                        package: None,
                    }],
                    skipped: vec![],
                },
                &RunContext::default(),
            )
            .unwrap()
            .remove(0)
    }

    #[test]
    fn clean_utf8_flags_and_zwj_emoji_are_not_findings() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("SKILL.md"),
            "Hello 🇺🇸\nFamily: 👨\u{200D}👩\u{200D}👧\n",
        )
        .unwrap();
        let out = run_on(dir.path());
        let report: serde_json::Value = serde_json::from_slice(&out.bytes).unwrap();
        assert_eq!(report["findings"].as_array().unwrap().len(), 0, "{report}");
    }

    #[test]
    fn smuggling_payloads_report_class_and_count_only() {
        let dir = tempfile::tempdir().unwrap();
        let payload = format!(
            "visible\nhidden{}\u{202E}abc\nzw{}\n",
            "\u{E0041}", "\u{200B}"
        );
        fs::write(dir.path().join("SKILL.md"), &payload).unwrap();
        let out = run_on(dir.path());
        let text = String::from_utf8(out.bytes).unwrap();
        assert!(!text.contains('\u{E0041}'));
        assert!(!text.contains('\u{202E}'));
        assert!(text.contains("unicode-tag"));
        assert!(text.contains("bidi-control"));
        assert!(text.contains("zero-width"));
        assert!(text.contains("\"line\":2") || text.contains("\"line\": 2"));
        let _ = PathBuf::from("SKILL.md");
    }
}
