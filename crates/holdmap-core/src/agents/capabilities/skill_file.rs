//! Load one `SKILL.md` into the facts a quality check needs.
//!
//! The instruction body is counted, then dropped. Nothing here is executed, and a symbolic
//! link is refused rather than followed.

use super::frontmatter::{self, MAX_HEADER_BYTES};
use serde::Serialize;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Bytes read from one skill file. A longer file is marked truncated.
const MAX_FILE_BYTES: u64 = 64 * 1024;

/// Facts from one skill file. The instruction text is not included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillLoad {
    /// The header parsed. False means a loader cannot read this file.
    pub header_ok: bool,
    /// Parent folder name. The spec requires the declared name to match it.
    pub folder: String,
    /// Declared name, when the header kept one.
    pub declared_name: Option<String>,
    /// The name key was present and rejected by the safety filter.
    pub name_rejected: bool,
    /// Description kept for display, when the header had a safe one.
    pub description: Option<String>,
    /// Characters in the folded description before display trimming.
    pub description_chars: u32,
    /// The description key was present and rejected by the safety filter.
    pub description_rejected: bool,
    /// Lines in the instruction body that were read.
    pub body_lines: u32,
    /// The read body has an example heading or the words "for example".
    pub has_example: bool,
    /// Deepest relative link, counted as directories below the skill folder.
    pub max_link_depth: u32,
    /// The file is longer than the read cap, so body facts cover only its start.
    pub truncated: bool,
    /// license, compatibility, metadata and allowed-tools have a shape a loader accepts.
    pub shape_ok: bool,
    /// Why the shape failed. A fixed sentence, never the field value.
    pub shape_detail: Option<String>,
}

/// Read `path` when it is a regular `SKILL.md` and not a link.
pub fn load_skill(path: &Path) -> Result<SkillLoad, String> {
    if path.file_name().and_then(|name| name.to_str()) != Some("SKILL.md") {
        return Err("Only a SKILL.md file can be loaded.".into());
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("A skill file has to be a regular file, not a link.".into());
    }
    let folder = path
        .parent()
        .and_then(|parent| parent.file_name())
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or("The skill folder has no name.")?
        .to_owned();
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    let truncated = metadata.len() > MAX_FILE_BYTES;
    let at_eof = !truncated;
    let Some(body_at) = header_end(&bytes, at_eof) else {
        return Ok(empty(folder, truncated));
    };
    let header = &bytes[..body_at.min(MAX_HEADER_BYTES)];
    let Some(read) = frontmatter::read_header(header, at_eof || body_at <= MAX_HEADER_BYTES) else {
        return Ok(empty(folder, truncated));
    };
    let body = String::from_utf8_lossy(&bytes[body_at..]);
    let body = body.trim_start_matches(['\n', '\r']);
    Ok(SkillLoad {
        header_ok: true,
        folder,
        declared_name: read.name,
        name_rejected: read.name_rejected,
        description: read.description,
        description_chars: u32::try_from(read.description_chars).unwrap_or(u32::MAX),
        description_rejected: read.description_rejected,
        body_lines: body_lines(body),
        has_example: has_example(body),
        max_link_depth: max_link_depth(body),
        truncated,
        shape_ok: read.shape_ok,
        shape_detail: read.shape_detail.map(str::to_owned),
    })
}

fn empty(folder: String, truncated: bool) -> SkillLoad {
    SkillLoad {
        header_ok: false,
        folder,
        declared_name: None,
        name_rejected: false,
        description: None,
        description_chars: 0,
        description_rejected: false,
        body_lines: 0,
        has_example: false,
        max_link_depth: 0,
        truncated,
        shape_ok: true,
        shape_detail: None,
    }
}

/// Byte index where the instruction body starts, when the header fence closes inside `bytes`.
fn header_end(bytes: &[u8], at_eof: bool) -> Option<usize> {
    let mut lines = bytes.split_inclusive(|byte| *byte == b'\n');
    let first = lines.next()?;
    if line(first) != b"---" {
        return None;
    }
    let mut end = first.len();
    for current in lines {
        let closed = line(current) == b"---" && (current.ends_with(b"\n") || at_eof);
        end += current.len();
        if closed {
            return Some(end);
        }
    }
    None
}

fn line(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

fn body_lines(body: &str) -> u32 {
    if body.is_empty() {
        return 0;
    }
    u32::try_from(body.lines().count()).unwrap_or(u32::MAX)
}

fn has_example(body: &str) -> bool {
    body.lines().any(|line| {
        let trimmed = line.trim();
        let heading = trimmed.trim_start_matches('#').trim();
        (trimmed.starts_with('#')
            && (heading.eq_ignore_ascii_case("example")
                || heading.eq_ignore_ascii_case("examples")))
            || trimmed.to_ascii_lowercase().contains("for example")
    })
}

/// Directories below the skill folder in a relative markdown link. `..` is too deep to follow.
fn max_link_depth(body: &str) -> u32 {
    let mut depth = 0;
    let bytes = body.as_bytes();
    let mut index = 0;
    while let Some(relative) = bytes[index..].iter().position(|byte| *byte == b']') {
        let start = index + relative;
        if bytes.get(start + 1) != Some(&b'(') {
            index = start + 1;
            continue;
        }
        let Some(end) = bytes[start + 2..].iter().position(|byte| *byte == b')') else {
            break;
        };
        let target = &body[start + 2..start + 2 + end];
        index = start + 2 + end + 1;
        let target = target.split(['?', '#']).next().unwrap_or(target).trim();
        if target.is_empty()
            || target.starts_with('#')
            || target.starts_with("http://")
            || target.starts_with("https://")
        {
            continue;
        }
        if target.split(['/', '\\']).any(|part| part == "..") {
            return u32::MAX;
        }
        let directories = target
            .split(['/', '\\'])
            .filter(|part| !part.is_empty() && *part != ".")
            .count()
            .saturating_sub(1);
        depth = depth.max(u32::try_from(directories).unwrap_or(u32::MAX));
    }
    depth
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_well_formed_skill_loads_its_facts_and_drops_the_body() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("pdf-processing");
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("SKILL.md");
        std::fs::write(
            &path,
            "---\nname: pdf-processing\ndescription: Extract text from PDFs. Use when the user mentions PDFs.\n---\n# Steps\nSee [the guide](references/guide.md).\n\n## Example\nA filled form.\n",
        )
        .unwrap();
        let loaded = load_skill(&path).unwrap();
        assert!(loaded.header_ok);
        assert_eq!(loaded.folder, "pdf-processing");
        assert_eq!(loaded.declared_name.as_deref(), Some("pdf-processing"));
        assert!(loaded
            .description
            .as_deref()
            .unwrap()
            .contains("Extract text"));
        assert!(loaded.has_example);
        assert_eq!(loaded.max_link_depth, 1);
        assert!(!loaded.truncated);
        let debug = format!("{loaded:?}");
        assert!(!debug.contains("A filled form"));
    }

    #[test]
    fn a_link_or_a_wrong_file_name_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let notes = directory.path().join("NOTES.md");
        std::fs::write(&notes, "---\nname: notes\ndescription: Notes.\n---\n").unwrap();
        assert!(load_skill(&notes).is_err());
    }
}
