//! Whether a loaded skill file would be accepted, and whether it is good or best.
//!
//! This is the check the desktop app, the CLI and MCP share. It reads facts only.
//! The instruction text is never part of the result. A browser preview that has not
//! loaded the file uses the same bands on the header fields it already holds.

use super::skill_file::SkillLoad;
use serde::Serialize;

/// How far a skill file gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillVerdict {
    /// A loader would reject the file.
    Blocked,
    /// A loader would accept it. The description is not yet specific enough.
    Loads,
    /// The description says what the skill does and when to use it.
    Good,
    /// Good, and the body is short, has an example, and stays one folder deep.
    Best,
}

impl SkillVerdict {
    /// The word shown next to the metrics.
    pub fn label(self) -> &'static str {
        match self {
            Self::Blocked => "Won't load",
            Self::Loads => "Loads",
            Self::Good => "Good",
            Self::Best => "Best",
        }
    }
}

/// One check and its result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillMetric {
    /// Stable id: name, folder, description, specific, when, person, lines, example, depth, header.
    pub id: String,
    /// Short name of the check.
    pub label: String,
    /// `pass`, `fail`, or `unknown`.
    pub state: String,
    /// What to do about it, or what passed.
    pub detail: String,
}

/// The verdict and every check behind it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillQuality {
    /// `blocked`, `loads`, `good`, or `best`.
    pub verdict: SkillVerdict,
    /// The verdict in words.
    pub label: String,
    /// Checks, in the order a reader should fix them.
    pub metrics: Vec<SkillMetric>,
}

/// Which edit a metric belongs to. Shared by the CLI and MCP text.
pub fn metric_group(id: &str) -> &'static str {
    match id {
        "header" | "fields" | "name" | "folder" | "description" => "To load",
        "specific" | "when" | "person" => "To be chosen",
        _ => "To be best",
    }
}

/// A skill whose file could not be read. The reason never includes a path.
pub fn unreadable() -> SkillQuality {
    SkillQuality {
        verdict: SkillVerdict::Blocked,
        label: SkillVerdict::Blocked.label().into(),
        metrics: vec![metric(
            "header",
            "Header",
            "fail",
            "The skill file could not be read.",
        )],
    }
}

/// Score a skill file that was loaded with [`super::load_skill`].
pub fn assess(load: &SkillLoad) -> SkillQuality {
    let mut metrics = Vec::new();
    if !load.header_ok {
        metrics.push(metric(
            "header",
            "Header",
            "fail",
            "The file has no skill header a loader can read.",
        ));
    } else if !load.shape_ok {
        metrics.push(metric(
            "fields",
            "Fields",
            "fail",
            load.shape_detail
                .clone()
                .unwrap_or_else(|| "A header field has a shape a loader cannot read.".into()),
        ));
    }
    let declared = load.declared_name.as_deref();
    let name_pass = declared.is_some_and(spec_name);
    metrics.push(metric(
        "name",
        "Name",
        if name_pass { "pass" } else { "fail" },
        if name_pass {
            format!("{} can be loaded.", declared.unwrap_or_default())
        } else if load.name_rejected {
            "The name was left out because it is not safe to keep.".into()
        } else {
            "A loader needs a lowercase name of up to 64 letters, numbers and hyphens.".into()
        },
    ));
    let folder_pass = name_pass && declared == Some(load.folder.as_str());
    metrics.push(metric(
        "folder",
        "Folder",
        if folder_pass { "pass" } else { "fail" },
        if folder_pass {
            format!("The name matches the {} folder.", load.folder)
        } else {
            format!("The name has to match the {} folder.", load.folder)
        },
    ));
    let description = load.description.as_deref().unwrap_or("");
    let chars = load.description_chars;
    let within_limit = (1..=1024).contains(&chars);
    // A description holdmap hides is still text a loader can accept.
    let hidden = load.description.is_none() && load.description_rejected && within_limit;
    let description_pass = within_limit && (load.description.is_some() || hidden);
    metrics.push(metric(
        "description",
        "Description",
        if description_pass { "pass" } else { "fail" },
        if description_pass {
            if hidden {
                format!("{chars} characters. A loader can read it. It is hidden because it looks like a secret, a URL, or markup.")
            } else if chars > u32::try_from(description.chars().count()).unwrap_or(u32::MAX) {
                format!("{chars} characters. The display keeps the first 300.")
            } else if chars == 1 {
                "1 character.".into()
            } else {
                format!("{chars} characters.")
            }
        } else if load.description_rejected {
            if chars > 1024 {
                format!("{chars} characters. A loader keeps at most 1024.")
            } else {
                "The description was left out because it looks like a secret, a URL, or markup."
                    .into()
            }
        } else {
            "A loader needs a description of what the skill does.".into()
        },
    ));
    let loads = load.header_ok && load.shape_ok && name_pass && folder_pass && description_pass;
    let judged = description_pass && !hidden;
    let specific =
        judged && !vague(description) && (description.chars().count() >= 40 || chars >= 40);
    let when = judged && says_when(description);
    let person = judged && third_person(description);
    metrics.push(metric(
        "specific",
        "Specific",
        author_state(judged, specific),
        if !judged {
            "The description is not displayed, so this was not judged."
        } else if specific {
            "The description says what the skill does."
        } else {
            "Say what the skill does in a sentence of its own, not a vague label."
        },
    ));
    metrics.push(metric(
        "when",
        "When to use it",
        author_state(judged, when),
        if !judged {
            "The description is not displayed, so this was not judged."
        } else if when {
            "The description says when the skill should be used."
        } else {
            "Add when to use it, so an agent can choose this skill."
        },
    ));
    metrics.push(metric(
        "person",
        "Third person",
        author_state(judged, person),
        if !judged {
            "The description is not displayed, so this was not judged."
        } else if person {
            "The description is written in the third person."
        } else {
            "Write the description about the skill, not as “I” or “you”."
        },
    ));
    let good = loads && judged && specific && when && person;
    let body = body_metrics(load);
    let body_pass = !load.truncated && body.iter().all(|item| item.state == "pass");
    metrics.extend(body);
    let verdict = if !loads {
        SkillVerdict::Blocked
    } else if !good {
        SkillVerdict::Loads
    } else if body_pass {
        SkillVerdict::Best
    } else {
        SkillVerdict::Good
    };
    SkillQuality {
        label: verdict.label().into(),
        verdict,
        metrics,
    }
}

fn body_metrics(load: &SkillLoad) -> Vec<SkillMetric> {
    if !load.header_ok {
        return vec![
            metric(
                "lines",
                "Length",
                "unknown",
                "Load the skill file to count its instructions.",
            ),
            metric(
                "example",
                "Example",
                "unknown",
                "Load the skill file to look for an example.",
            ),
            metric(
                "depth",
                "References",
                "unknown",
                "Load the skill file to check how deep its references go.",
            ),
        ];
    }
    if load.truncated && load.body_lines <= 500 && load.max_link_depth <= 1 {
        let note = "The file is longer than 64 KiB, so this covers only its start.";
        return vec![
            metric("lines", "Length", "unknown", note),
            metric(
                "example",
                "Example",
                if load.has_example { "pass" } else { "unknown" },
                if load.has_example {
                    "An example is in the part that was read."
                } else {
                    note
                },
            ),
            metric("depth", "References", "unknown", note),
        ];
    }
    vec![
        metric(
            "lines",
            "Length",
            if load.body_lines <= 500 {
                "pass"
            } else {
                "fail"
            },
            if load.body_lines <= 500 {
                format!("{} instruction lines.", load.body_lines)
            } else {
                format!("{} instruction lines. Keep the body under 500 and move the rest to another file.", load.body_lines)
            },
        ),
        metric(
            "example",
            "Example",
            if load.has_example { "pass" } else { "fail" },
            if load.has_example {
                "The body includes an example."
            } else {
                "Add an Example section, or one concrete “for example”."
            },
        ),
        metric(
            "depth",
            "References",
            if load.max_link_depth <= 1 {
                "pass"
            } else {
                "fail"
            },
            if load.max_link_depth <= 1 {
                "References stay in the skill folder or one folder down."
            } else {
                "A reference goes more than one folder down. Move it up."
            },
        ),
    ]
}

fn metric(id: &str, label: &str, state: &str, detail: impl Into<String>) -> SkillMetric {
    SkillMetric {
        id: id.into(),
        label: label.into(),
        state: state.into(),
        detail: detail.into(),
    }
}

fn author_state(judged: bool, ok: bool) -> &'static str {
    if !judged {
        "unknown"
    } else if ok {
        "pass"
    } else {
        "fail"
    }
}

fn spec_name(name: &str) -> bool {
    let count = name.chars().count();
    (1..=64).contains(&count)
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name.chars().all(|character| {
            character == '-' || character.is_ascii_digit() || character.is_lowercase()
        })
}

fn word(text: &str, expected: &str) -> bool {
    text.split(|character: char| !character.is_ascii_alphanumeric())
        .any(|part| part.eq_ignore_ascii_case(expected))
}

fn says_when(description: &str) -> bool {
    word(description, "when") || word(description, "before")
}

fn third_person(description: &str) -> bool {
    let start = description.trim_start();
    let first = start.split_whitespace().next().unwrap_or("");
    if first.eq_ignore_ascii_case("i") || first.eq_ignore_ascii_case("you") {
        return false;
    }
    let lower = description.to_ascii_lowercase();
    !["i can", "i will", "you can", "you should"]
        .iter()
        .any(|phrase| lower.contains(phrase))
}

fn vague(description: &str) -> bool {
    let text = description.trim();
    text.chars().count() < 25
        || ["helps with", "help with", "processes data", "does stuff"]
            .iter()
            .any(|prefix| {
                let Some(head) = text.get(..prefix.len()) else {
                    return false;
                };
                if !head.eq_ignore_ascii_case(prefix) {
                    return false;
                }
                match text[prefix.len()..].chars().next() {
                    None => true,
                    Some(character) => character.is_whitespace() || character == '.',
                }
            })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::load_skill;

    fn file(body: &str) -> SkillLoad {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("pdf-processing");
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("SKILL.md");
        std::fs::write(&path, body).unwrap();
        load_skill(&path).unwrap()
    }

    #[test]
    fn a_specific_skill_with_an_example_is_best() {
        let loaded = file("---\nname: pdf-processing\ndescription: Extract text from PDFs. Use when the user mentions PDFs.\n---\n# Steps\nSee [the guide](references/guide.md).\n\n## Example\nA filled form.\n");
        let quality = assess(&loaded);
        assert_eq!(quality.verdict, SkillVerdict::Best);
        assert!(!format!("{quality:?}").contains("A filled form"));
    }

    #[test]
    fn a_deep_reference_stays_good() {
        let loaded = file("---\nname: pdf-processing\ndescription: Extract text from PDFs. Use when the user mentions PDFs.\n---\n## Example\nSee [the notes](references/deep/notes.md).\n");
        assert_eq!(assess(&loaded).verdict, SkillVerdict::Good);
    }

    #[test]
    fn a_hidden_description_still_loads_and_is_not_judged() {
        let loaded = file("---\nname: pdf-processing\ndescription: See https://example.invalid/docs before sharing a PDF.\n---\n## Example\nA filled form.\n");
        let quality = assess(&loaded);
        assert_eq!(quality.verdict, SkillVerdict::Loads);
        let rendered = format!("{quality:?}");
        assert!(!rendered.contains("example.invalid"));
        assert!(!rendered.contains("A filled form"));
    }

    #[test]
    fn a_list_where_text_is_required_will_not_load() {
        let loaded = file("---\nname: pdf-processing\ndescription: Extract text from PDFs. Use when the user mentions PDFs.\nlicense:\n  - Apache-2.0\n---\n## Example\nOne file.\n");
        assert_eq!(assess(&loaded).verdict, SkillVerdict::Blocked);
    }

    #[test]
    fn a_unicode_name_that_matches_its_folder_can_load() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("écriture");
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("SKILL.md");
        std::fs::write(&path, "---\nname: écriture\ndescription: Draft a short note. Use when the user asks for a note before sending it.\n---\n## Example\nOne note.\n").unwrap();
        assert_eq!(
            assess(&load_skill(&path).unwrap()).verdict,
            SkillVerdict::Best
        );
    }

    #[test]
    fn a_wrong_shaped_field_is_a_load_change() {
        assert_eq!(metric_group("fields"), "To load");
        assert_eq!(metric_group("when"), "To be chosen");
        assert_eq!(metric_group("example"), "To be best");
    }

    #[test]
    fn a_name_that_does_not_match_the_folder_will_not_load() {
        let loaded = file("---\nname: other-name\ndescription: Extract text from PDFs before sharing them with a reader.\n---\n## Example\nOne file.\n");
        assert_eq!(assess(&loaded).verdict, SkillVerdict::Blocked);
    }
}
