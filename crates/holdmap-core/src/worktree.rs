//! Git worktrees grouped under their main repository.
//!
//! Only git metadata is read: the `.git` file or directory, `gitdir:` pointers, `HEAD`,
//! `commondir` and the `worktrees/` folder names. Source files, diffs and file bodies are
//! never opened.

use crate::agents::AgentsReport;
use crate::model::{PortEntry, Protocol};
use crate::process::ProcessTable;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// How a checkout relates to its repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum WorktreeKind {
    /// The original checkout (`.git` is a directory).
    #[default]
    Main,
    /// A linked worktree (`.git` is a `gitdir:` file).
    Linked,
}

/// One checkout of a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeRef {
    /// Main repository folder name.
    #[serde(default)]
    pub repo: String,
    /// Main repository root.
    #[serde(default)]
    pub repo_root: PathBuf,
    /// Worktree folder name (`main` for the original checkout).
    #[serde(default)]
    pub name: String,
    /// This checkout's root.
    #[serde(default)]
    pub path: PathBuf,
    /// Current branch, when `HEAD` names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Main or linked.
    #[serde(default)]
    pub kind: WorktreeKind,
}

/// One worktree with the agents, ports and containers attributed to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeView {
    /// Checkout identity.
    #[serde(flatten)]
    pub worktree: WorktreeRef,
    /// Running agent ids whose folders sit in this checkout.
    #[serde(default)]
    pub agents: Vec<String>,
    /// Listening ports attributed to this checkout.
    #[serde(default)]
    pub ports: Vec<u16>,
    /// Port entry ids.
    #[serde(default)]
    pub entry_ids: Vec<String>,
    /// Container names publishing from this checkout, when known.
    #[serde(default)]
    pub containers: Vec<String>,
    /// A coding agent is running in this checkout.
    #[serde(default)]
    pub agent_running: bool,
    /// Dev servers or other processes are still running here.
    #[serde(default)]
    pub leftover: bool,
}

/// The same port claimed by two worktrees of one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortCollision {
    /// Main repository folder name.
    #[serde(default)]
    pub repo: String,
    /// Port number.
    #[serde(default)]
    pub port: u16,
    /// Transport.
    #[serde(default = "tcp")]
    pub protocol: Protocol,
    /// Worktree names that hold the port.
    #[serde(default)]
    pub worktrees: Vec<String>,
    /// Port entry ids.
    #[serde(default)]
    pub entry_ids: Vec<String>,
}

/// A worktree whose agent has exited while its servers are still running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftoverWorktree {
    /// Main repository folder name.
    pub repo: String,
    /// Worktree name.
    pub worktree: String,
    /// Checkout path.
    #[serde(default)]
    pub path: PathBuf,
    /// Ports still held.
    #[serde(default)]
    pub ports: Vec<u16>,
    /// Port entry ids, for the reviewed stop plan.
    #[serde(default)]
    pub entry_ids: Vec<String>,
}

/// Worktrees of one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoWorktrees {
    /// Main repository folder name.
    pub repo: String,
    /// Main repository root.
    pub repo_root: PathBuf,
    /// Checkouts, main first.
    pub worktrees: Vec<WorktreeView>,
}

/// Grouped worktrees plus the two Needs-you signals.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeReport {
    /// Repositories that have at least one observed checkout.
    pub repos: Vec<RepoWorktrees>,
    /// Same port claimed across worktrees of one repository.
    pub collisions: Vec<PortCollision>,
    /// Worktrees whose agent exited while servers stayed up.
    pub leftover: Vec<LeftoverWorktree>,
}

impl WorktreeReport {
    /// True when nothing was grouped.
    pub fn is_empty(&self) -> bool {
        self.repos.is_empty() && self.collisions.is_empty() && self.leftover.is_empty()
    }
}

fn tcp() -> Protocol {
    Protocol::Tcp
}

const MAX_GIT_BYTES: usize = 4096;
const MAX_WORKTREES: usize = 64;

fn read_small(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() as usize > MAX_GIT_BYTES {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn gitdir_from_file(git_file: &Path, checkout: &Path) -> Option<PathBuf> {
    let content = read_small(git_file)?;
    let raw = content.trim().strip_prefix("gitdir:")?.trim();
    let path = PathBuf::from(raw);
    Some(if path.is_absolute() {
        path
    } else {
        checkout.join(path)
    })
}

fn branch_of(git_dir: &Path) -> Option<String> {
    let head = read_small(&git_dir.join("HEAD"))?;
    let head = head.trim();
    Some(match head.strip_prefix("ref: refs/heads/") {
        Some(b) => b.to_string(),
        None => head.chars().take(7).collect(),
    })
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo")
        .to_string()
}

fn normalize(path: PathBuf) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn common_dir(git_dir: &Path) -> PathBuf {
    if let Some(text) = read_small(&git_dir.join("commondir")) {
        let raw = PathBuf::from(text.trim());
        return normalize(if raw.is_absolute() {
            raw
        } else {
            git_dir.join(raw)
        });
    }
    git_dir.to_path_buf()
}

fn main_root_from_common(common: &Path) -> PathBuf {
    if common.file_name().and_then(|n| n.to_str()) == Some(".git") {
        common
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| common.to_path_buf())
    } else {
        common.to_path_buf()
    }
}

/// Identify the worktree that contains `dir`, from git metadata only.
pub fn identify(dir: &Path) -> Option<WorktreeRef> {
    let mut current = Some(dir);
    for _ in 0..12 {
        let checkout = current?;
        let git = checkout.join(".git");
        if git.is_dir() {
            return Some(WorktreeRef {
                repo: folder_name(checkout),
                repo_root: checkout.to_path_buf(),
                name: "main".into(),
                path: checkout.to_path_buf(),
                branch: branch_of(&git),
                kind: WorktreeKind::Main,
            });
        }
        if git.is_file() {
            let git_dir = gitdir_from_file(&git, checkout)?;
            let common = common_dir(&git_dir);
            let repo_root = main_root_from_common(&common);
            let linked = git_dir
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                == Some("worktrees")
                || git_dir.to_string_lossy().contains("/worktrees/")
                || git_dir.to_string_lossy().contains("\\worktrees\\");
            let name = if linked {
                git_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("worktree")
                    .to_string()
            } else {
                folder_name(checkout)
            };
            return Some(WorktreeRef {
                repo: folder_name(&repo_root),
                repo_root,
                name: if linked { name } else { "main".into() },
                path: checkout.to_path_buf(),
                branch: branch_of(&git_dir),
                kind: if linked {
                    WorktreeKind::Linked
                } else {
                    WorktreeKind::Main
                },
            });
        }
        current = checkout.parent();
    }
    None
}

/// Linked worktrees registered under a main repository's `.git/worktrees`.
pub fn registered(repo_root: &Path) -> Vec<WorktreeRef> {
    let dir = repo_root.join(".git").join("worktrees");
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten().take(MAX_WORKTREES) {
        let git_dir = entry.path();
        if !git_dir.is_dir() {
            continue;
        }
        let Some(pointer) = read_small(&git_dir.join("gitdir")) else {
            continue;
        };
        let git_file = PathBuf::from(pointer.trim());
        let checkout = git_file.parent().map(Path::to_path_buf).unwrap_or(git_file);
        out.push(WorktreeRef {
            repo: folder_name(repo_root),
            repo_root: repo_root.to_path_buf(),
            name: entry.file_name().to_string_lossy().into_owned(),
            path: checkout,
            branch: branch_of(&git_dir),
            kind: WorktreeKind::Linked,
        });
    }
    out
}

fn path_in(child: &Path, root: &Path) -> bool {
    child == root || child.starts_with(root)
}

fn entry_worktree(entry: &PortEntry) -> Option<WorktreeRef> {
    if let Some(w) = &entry.worktree {
        return Some(w.clone());
    }
    entry
        .project
        .as_ref()
        .and_then(|p| identify(&p.root).or_else(|| p.git_root.as_deref().and_then(identify)))
        .or_else(|| {
            entry
                .process
                .as_ref()
                .and_then(|p| p.cwd.as_deref())
                .and_then(identify)
        })
}

/// Attribute `entry` to a worktree when git metadata confirms one.
pub fn attach_entry(entry: &mut PortEntry) {
    if entry.worktree.is_some() {
        return;
    }
    entry.worktree = entry_worktree(entry);
}

/// Build the grouped worktree report from a scan and agents report.
pub fn report(
    entries: &[PortEntry],
    agents: &AgentsReport,
    table: &ProcessTable,
) -> WorktreeReport {
    let mut by_repo: BTreeMap<PathBuf, RepoWorktrees> = BTreeMap::new();
    let mut seen: HashSet<(PathBuf, String)> = HashSet::new();

    let mut consider = |wt: WorktreeRef| {
        if !seen.insert((wt.repo_root.clone(), wt.name.clone())) {
            return;
        }
        let repo = by_repo
            .entry(wt.repo_root.clone())
            .or_insert(RepoWorktrees {
                repo: wt.repo.clone(),
                repo_root: wt.repo_root.clone(),
                worktrees: Vec::new(),
            });
        repo.worktrees.push(WorktreeView {
            worktree: wt,
            agents: Vec::new(),
            ports: Vec::new(),
            entry_ids: Vec::new(),
            containers: Vec::new(),
            agent_running: false,
            leftover: false,
        });
    };

    for entry in entries {
        if let Some(wt) = entry_worktree(entry) {
            let root = wt.repo_root.clone();
            consider(wt);
            for extra in registered(&root) {
                consider(extra);
            }
            if let Some(main) = identify(&root) {
                consider(main);
            }
        }
    }
    for agent in &agents.agents {
        if let Some(wt) = agent.worktree.clone().or_else(|| {
            agent
                .folders
                .iter()
                .find(|f| f.source != crate::agents::FolderSource::Recent)
                .and_then(|f| identify(&f.path))
        }) {
            let root = wt.repo_root.clone();
            consider(wt);
            for extra in registered(&root) {
                consider(extra);
            }
        }
    }

    let agent_paths: Vec<(String, PathBuf)> = agents
        .agents
        .iter()
        .flat_map(|a| {
            a.folders
                .iter()
                .filter(|f| f.source != crate::agents::FolderSource::Recent)
                .map(|f| (a.id.clone(), f.path.clone()))
                .chain(a.worktree.as_ref().map(|w| (a.id.clone(), w.path.clone())))
        })
        .collect();

    for repo in by_repo.values_mut() {
        repo.worktrees.sort_by(|a, b| {
            (a.worktree.kind != WorktreeKind::Main, &a.worktree.name)
                .cmp(&(b.worktree.kind != WorktreeKind::Main, &b.worktree.name))
        });
        for view in &mut repo.worktrees {
            for (id, path) in &agent_paths {
                if path_in(path, &view.worktree.path) && !view.agents.contains(id) {
                    view.agents.push(id.clone());
                }
            }
            view.agent_running = !view.agents.is_empty();
            for entry in entries {
                let Some(wt) = entry_worktree(entry) else {
                    continue;
                };
                if wt.path != view.worktree.path && wt.name != view.worktree.name {
                    continue;
                }
                if wt.repo_root != view.worktree.repo_root {
                    continue;
                }
                if !view.ports.contains(&entry.port) {
                    view.ports.push(entry.port);
                }
                view.entry_ids.push(entry.id.clone());
                if let Some(c) = &entry.container {
                    if !view.containers.contains(&c.name) {
                        view.containers.push(c.name.clone());
                    }
                }
            }
            let live_here = table.iter().any(|p| {
                p.cwd
                    .as_deref()
                    .is_some_and(|cwd| path_in(cwd, &view.worktree.path))
            });
            view.leftover = !view.agent_running && (!view.ports.is_empty() || live_here);
        }
    }

    let mut collisions = Vec::new();
    let mut leftover = Vec::new();
    for repo in by_repo.values() {
        let mut ports: HashMap<(u16, Protocol), Vec<&WorktreeView>> = HashMap::new();
        for view in &repo.worktrees {
            if view.leftover {
                leftover.push(LeftoverWorktree {
                    repo: repo.repo.clone(),
                    worktree: view.worktree.name.clone(),
                    path: view.worktree.path.clone(),
                    ports: view.ports.clone(),
                    entry_ids: view.entry_ids.clone(),
                });
            }
            for entry in entries {
                let Some(wt) = entry_worktree(entry) else {
                    continue;
                };
                if wt.repo_root != repo.repo_root {
                    continue;
                }
                if wt.path != view.worktree.path && wt.name != view.worktree.name {
                    continue;
                }
                ports
                    .entry((entry.port, entry.protocol))
                    .or_default()
                    .push(view);
            }
        }
        for ((port, protocol), views) in ports {
            let names: BTreeSet<&str> = views.iter().map(|v| v.worktree.name.as_str()).collect();
            if names.len() < 2 {
                continue;
            }
            let mut entry_ids: Vec<String> = entries
                .iter()
                .filter(|e| e.port == port && e.protocol == protocol)
                .filter(|e| entry_worktree(e).is_some_and(|wt| wt.repo_root == repo.repo_root))
                .map(|e| e.id.clone())
                .collect();
            entry_ids.sort();
            entry_ids.dedup();
            collisions.push(PortCollision {
                repo: repo.repo.clone(),
                port,
                protocol,
                worktrees: names.into_iter().map(str::to_string).collect(),
                entry_ids,
            });
        }
    }
    collisions.sort_by_key(|c| (c.repo.clone(), c.port));
    leftover.sort_by(|a, b| (&a.repo, &a.worktree).cmp(&(&b.repo, &b.worktree)));

    WorktreeReport {
        repos: by_repo.into_values().collect(),
        collisions,
        leftover,
    }
}

/// Collision-free TCP ports for a worktree, preferring ports not used by sibling worktrees.
pub fn suggest_ports(
    report: &WorktreeReport,
    worktree: &str,
    near: u16,
    taken: &HashSet<u16>,
    count: usize,
) -> Vec<u16> {
    let mut blocked = taken.clone();
    for repo in &report.repos {
        for view in &repo.worktrees {
            if view.worktree.name == worktree || view.worktree.path.to_string_lossy() == worktree {
                continue;
            }
            blocked.extend(view.ports.iter().copied());
        }
    }
    for collision in &report.collisions {
        blocked.insert(collision.port);
    }
    (near..=65535)
        .filter(|p| !blocked.contains(p))
        .take(count.clamp(1, 16))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    #[test]
    fn identifies_main_and_linked_worktrees_from_git_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let main = tmp.path().join("shop");
        fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
        write(&main.join(".git/HEAD"), "ref: refs/heads/main\n");
        let linked = tmp.path().join("shop-feat");
        fs::create_dir_all(&linked).unwrap();
        write(
            &linked.join(".git"),
            &format!("gitdir: {}\n", main.join(".git/worktrees/feat").display()),
        );
        write(
            &main.join(".git/worktrees/feat/gitdir"),
            &format!("{}\n", linked.join(".git").display()),
        );
        write(
            &main.join(".git/worktrees/feat/HEAD"),
            "ref: refs/heads/feat\n",
        );
        write(&main.join(".git/worktrees/feat/commondir"), "../..\n");

        let main_wt = identify(&main).unwrap();
        assert_eq!(main_wt.kind, WorktreeKind::Main);
        assert_eq!(main_wt.branch.as_deref(), Some("main"));
        let linked_wt = identify(&linked).unwrap();
        assert_eq!(linked_wt.kind, WorktreeKind::Linked);
        assert_eq!(linked_wt.name, "feat");
        assert_eq!(linked_wt.repo, "shop");
        assert_eq!(linked_wt.branch.as_deref(), Some("feat"));
        let listed = registered(&main);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "feat");
    }
}
