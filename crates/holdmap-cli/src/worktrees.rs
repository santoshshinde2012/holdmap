//! `holdmap worktrees`: git worktrees grouped under their main repository, with attributed
//! ports, agents, collisions and leftover servers. Git metadata only; never file bodies.

use crate::style::{self, dim, paint, S};
use anyhow::{Context, Result};
use clap::Args;
use holdmap_core::{Engine, ScanOptions};

#[derive(Args, Debug)]
pub struct WorktreesArgs {
    /// Machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
}

pub fn run(a: &WorktreesArgs, docker: bool) -> Result<u8> {
    let e = Engine::new(&ScanOptions {
        all_states: false,
        docker,
    })
    .context("failed to scan processes")?;
    let report = e.agents();
    if a.json {
        println!("{}", serde_json::to_string_pretty(&report.worktrees)?);
    } else {
        print!("{}", style::terminal_text(&render(&report.worktrees)));
    }
    Ok(crate::exit::OK)
}

pub fn render(report: &holdmap_core::worktree::WorktreeReport) -> String {
    if report.repos.is_empty() {
        return "No git worktrees were observed.\n".into();
    }
    let mut out = String::new();
    for repo in &report.repos {
        out.push_str(&format!("{}\n", paint(&repo.repo, S::Bold)));
        for view in &repo.worktrees {
            let branch = view.worktree.branch.as_deref().unwrap_or("unknown");
            let kind = match view.worktree.kind {
                holdmap_core::worktree::WorktreeKind::Main => "main",
                holdmap_core::worktree::WorktreeKind::Linked => "worktree",
            };
            out.push_str(&format!(
                "  {}  {} ({})  {}\n",
                view.worktree.name,
                branch,
                kind,
                dim(view.worktree.path.display().to_string())
            ));
            if !view.ports.is_empty() {
                out.push_str(&format!(
                    "       ports {}\n",
                    view.ports
                        .iter()
                        .map(|p| format!(":{p}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                ));
            }
            if view.leftover {
                out.push_str("       leftover: agent exited, servers still running\n");
            }
        }
    }
    for c in &report.collisions {
        out.push_str(&format!(
            "collision  {} :{}  {}\n",
            c.repo,
            c.port,
            c.worktrees.join(", ")
        ));
    }
    out
}
