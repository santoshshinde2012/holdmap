//! holdmap — see which ports, agents and tools are running, and stop the right thing safely.

mod activity;
mod agent_actions;
mod agent_flow;
mod agents;
mod analyzers;
mod analyzers_mcp;
mod analyzers_trust;
mod changes;
mod commands;
mod graph;
mod needs;
mod project_policy;
mod remote;
mod render;
mod shell;
mod stack;
mod state;
mod style;
mod tui;
mod watch;
mod worktrees;

#[cfg(test)]
mod cli_docs;

use clap::{Args, CommandFactory, Parser, Subcommand};
use std::io::IsTerminal;
use std::process::ExitCode;
use std::time::Duration;
use style::ColorChoice;

/// Exit codes (stable contract for scripts and agents).
pub mod exit {
    pub const OK: u8 = 0;
    /// Port busy / not found / still busy after stop / timeout.
    pub const BUSY: u8 = 1;
    pub const ERROR: u8 = 2;
    /// Blocked by the safety policy (protected process, OS service).
    pub const BLOCKED: u8 = 3;
    /// Needs elevated privileges (another user's or root's process).
    pub const ELEVATION: u8 = 4;
}

#[derive(Parser, Debug)]
#[command(
    name = "holdmap",
    version,
    about = "See which ports, agents and tools are running — and stop the right thing safely.",
    long_about = "holdmap shows every listening port with its owning process, project and framework, \
maps AI coding agents and developer tools (Claude Code, Cursor, Docker Desktop…) to the folders \
and ports they hold, explains in plain English why a port is busy (dev-server tree, Docker \
container, systemd/pm2/brew service, OS feature, TIME_WAIT, another user) and stops the correct \
thing gracefully, verifying the port is free afterwards.\n\nRun without arguments in a terminal \
to open the interactive TUI (Tab cycles Ports → Graph → Agents; c toggles MCP/skills in Agents).",
    after_help = "EXAMPLES:\n  holdmap                      Open the interactive TUI\n  holdmap list --dev           Only dev servers\n  holdmap explain 3000         Why is 3000 busy?\n  holdmap stop 3000            Gracefully stop whatever holds 3000\n  holdmap stop 3000 --dry-run  Show the plan only\n  holdmap run -p 3000 -- npm run dev\n  holdmap free-port --near 3000\n  holdmap wait 5432 --timeout 30s\n  holdmap graph                Which services depend on which\n  holdmap agents               Agents & tools: folders, access, ports\n  holdmap agents --stop-ports  Stop the ports they started\n  holdmap stop --cluster shop  Stop a whole stack, dependents first\n  holdmap up                   Start the services in .holdmap.toml\n  eval \"$(holdmap init zsh)\"   Explain port-in-use errors in your shell\n  holdmap watch                Stream new/closed/conflicting listeners\n\nEXIT CODES: 0 ok · 1 busy/not found/timeout · 2 error · 3 blocked by safety policy · 4 needs elevation"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    /// When to use colours.
    #[arg(
        long,
        global = true,
        value_enum,
        default_value = "auto",
        env = "HOLDMAP_COLOR"
    )]
    color: ColorChoice,

    /// Don't query Docker/Podman/OrbStack/Colima.
    #[arg(long, global = true)]
    no_docker: bool,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// List ports in use (listening sockets by default).
    #[command(visible_alias = "ls")]
    List(ListArgs),
    /// Show everything about a port: owner, process tree, project, plan.
    Inspect(PortArgs),
    /// Explain in plain English why a port is busy and what to do.
    #[command(visible_alias = "why")]
    Explain(PortArgs),
    /// Gracefully stop whatever holds a port (SIGTERM → SIGKILL), then verify it is free.
    ///
    /// Shows the stop plan and asks before signalling anything (`--dry-run` only shows it).
    /// Protected and operating-system processes are refused; `--allow-protected` permits
    /// soft-protected ones.
    Stop(StopArgs),
    /// Like `stop --force`: kill immediately (SIGKILL / TerminateProcess).
    ///
    /// Skips the graceful SIGTERM only: the plan, the confirmation and protection still apply.
    Kill(StopArgs),
    /// Print a free TCP port.
    FreePort(FreePortArgs),
    /// Wait until a port is accepting connections (or free, with --free).
    Wait(WaitArgs),
    /// Free a port (safely) and run a command on it, with PORT set.
    Run(RunArgs),
    /// Show which services talk to which (dependencies, clusters) as a tree, JSON, DOT or Mermaid.
    #[command(visible_alias = "mesh")]
    Graph(graph::GraphArgs),
    /// Show AI coding agents and developer tools: folders, access, ports and connections.
    Agents(agents::AgentsArgs),
    /// Record and inspect opt-in local agent activity metadata.
    Activity(activity::ActivityArgs),
    /// Opt-in analyzers (SkillSpector, OSV lookup): see what one gets, approve, run, revoke.
    Analyzers(analyzers::AnalyzersArgs),
    /// Findings from approved analyzers, as text, JSON or SARIF.
    Insights(analyzers::InsightsArgs),
    /// What needs you: exposed agents, wide access, risky settings, unpinned MCP servers.
    Needs(needs::NeedsArgs),
    /// Git worktrees grouped by repository, with ports, collisions and leftover servers.
    Worktrees(worktrees::WorktreesArgs),
    /// Recent local changes: names, ports and times only.
    Changes(changes::ChangesArgs),
    /// Stream port events: new listeners, closed listeners, conflicts.
    Watch(watch::WatchArgs),
    /// Pin a port (favourite): shown first and watched even when free.
    Pin(state::PinArgs),
    /// Remove a pin.
    Unpin(state::UnpinArgs),
    /// List pinned ports and whether they are in use.
    Pins {
        /// Machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Ports holdmap stopped recently, with the command that ran there.
    History(state::HistoryArgs),
    /// Stop what holds a port and start the same command again (or re-run it from history).
    Restart(state::RestartArgs),
    /// Open http://localhost:PORT in the browser.
    Open(state::OpenArgs),
    /// Start a project's services from its .holdmap.toml, dependencies first.
    Up(stack::UpArgs),
    /// Stop a project's services (dependents first), through the usual safety checks.
    Down(stack::DownArgs),
    /// Show a project's services: running, stopped or held by something else, with HTTP status.
    Status(stack::StatusArgs),
    /// Print a shell hook that explains "port already in use" errors, or write a .holdmap.toml.
    Init(InitArgs),
    /// Inspect another machine's ports over SSH (read-only, nothing to install remotely).
    Ssh(remote::SshArgs),
    /// Open the interactive terminal UI.
    Tui,
    /// Run the MCP (Model Context Protocol) server on stdio for AI coding assistants.
    Mcp {
        /// Send tool-call metadata to the explicitly configured local activity recorder.
        #[arg(long)]
        record_activity: bool,
    },
    /// Explain busy ports a failed command wanted (called by the `holdmap init` shell hook).
    #[command(hide = true)]
    Hint {
        /// Exit status of the failed command.
        #[arg(long)]
        exit_code: Option<i32>,
        /// The command line that failed.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Generate shell completions.
    Completions {
        /// Shell to generate completions for.
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// Print the man page (roff), or write one page per command with --out-dir.
    Man {
        /// Write `holdmap.1` and `holdmap-<command>.1` into this directory instead of printing.
        #[arg(long, value_name = "DIR")]
        out_dir: Option<std::path::PathBuf>,
    },
}

#[derive(Args, Debug)]
pub struct InitArgs {
    /// Print the integration script for this shell. Without a shell, write a starter
    /// .holdmap.toml from the dev servers running under the current directory.
    #[arg(value_enum)]
    pub shell: Option<shell::InitShell>,
    /// Overwrite an existing .holdmap.toml.
    #[arg(long)]
    pub force: bool,
    /// Print the project file instead of writing it.
    #[arg(long)]
    pub print: bool,
}

#[derive(Args, Debug, Default)]
pub struct ListArgs {
    /// Filter: words, `:3000`, `3000-3999`, `proto:udp`, `pid:123`, `user:me`.
    pub query: Vec<String>,
    /// Include non-listening sockets (ESTABLISHED, TIME_WAIT, …).
    #[arg(short, long)]
    pub all: bool,
    /// TCP only.
    #[arg(long, conflicts_with = "udp")]
    pub tcp: bool,
    /// UDP only.
    #[arg(long)]
    pub udp: bool,
    /// Only likely development servers (frameworks, projects, databases, containers).
    #[arg(short, long)]
    pub dev: bool,
    /// Only processes owned by you.
    #[arg(short, long)]
    pub mine: bool,
    /// Only ports reachable from the network (bound to 0.0.0.0 / ::).
    #[arg(short = 'x', long)]
    pub exposed: bool,
    /// Port range, e.g. 3000-3999.
    #[arg(short, long, value_parser = parse_range)]
    pub range: Option<(u16, u16)>,
    /// Sort order.
    #[arg(short, long, value_enum, default_value = "port")]
    pub sort: SortKey,
    /// Show the full command and user columns.
    #[arg(short, long)]
    pub wide: bool,
    /// Ask each TCP listener for its HTTP status and page title (a short `GET /`).
    #[arg(long)]
    pub http: bool,
    /// Machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum SortKey {
    #[default]
    Port,
    Pid,
    Name,
    Proto,
    Memory,
    Uptime,
}

#[derive(Args, Debug)]
pub struct PortArgs {
    /// Port number (e.g. 3000 or :3000).
    #[arg(value_parser = parse_port)]
    pub port: u16,
    /// Only consider UDP.
    #[arg(long)]
    pub udp: bool,
    /// Machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Clone, Default)]
pub struct StopArgs {
    /// Ports, `pid:<n>` or process names. Bare numbers are ports.
    pub targets: Vec<String>,
    /// Stop every dev server you own (what `holdmap list --dev --mine` shows).
    #[arg(long)]
    pub all_dev: bool,
    /// Stop a process by PID (repeatable).
    #[arg(long = "pid", value_name = "PID")]
    pub pids: Vec<u32>,
    /// Stop processes by exact name (repeatable).
    #[arg(long = "name", value_name = "NAME")]
    pub names: Vec<String>,
    /// Stop every service in a cluster (see `holdmap graph`), dependents first.
    #[arg(long = "cluster", value_name = "CLUSTER")]
    pub clusters: Vec<String>,
    /// Skip SIGTERM: SIGKILL / TerminateProcess immediately.
    #[arg(short, long)]
    pub force: bool,
    /// Don't ask for confirmation.
    #[arg(short, long)]
    pub yes: bool,
    /// Show the plan but don't do anything.
    #[arg(short = 'n', long)]
    pub dry_run: bool,
    /// Grace period before escalating to SIGKILL.
    #[arg(short, long, default_value = "5s", value_parser = holdmap_activity::timefmt::parse_duration)]
    pub timeout: Duration,
    /// Also allow stopping soft-protected processes and project `protect` ports.
    #[arg(long)]
    pub allow_protected: bool,
    /// Only stop the socket holder, not its dev-server tree.
    #[arg(long)]
    pub no_tree: bool,
    /// Only consider UDP sockets for port targets.
    #[arg(long)]
    pub udp: bool,
    /// Machine-readable JSON output (implies no prompt; requires --yes unless --dry-run).
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct FreePortArgs {
    /// Return the first free port at or after this one.
    #[arg(long, value_parser = parse_port)]
    pub near: Option<u16>,
    /// Search within a range, e.g. 3000-3999.
    #[arg(long, value_parser = parse_range, conflicts_with = "near")]
    pub range: Option<(u16, u16)>,
    /// How many ports to return.
    #[arg(short = 'c', long, default_value_t = 1)]
    pub count: usize,
    /// Machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct WaitArgs {
    /// Port number (e.g. 3000 or :3000).
    #[arg(value_parser = parse_port)]
    pub port: u16,
    /// Give up after this long (exit code 1).
    #[arg(short, long, default_value = "30s", value_parser = holdmap_activity::timefmt::parse_duration)]
    pub timeout: Duration,
    /// Wait until the port is free instead.
    #[arg(long)]
    pub free: bool,
    /// Polling interval.
    #[arg(long, default_value = "200ms", value_parser = holdmap_activity::timefmt::parse_duration)]
    pub interval: Duration,
    /// Print nothing; just use the exit code.
    #[arg(short, long)]
    pub quiet: bool,
    /// Machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct RunArgs {
    /// Port the command needs.
    #[arg(short, long, value_parser = parse_port)]
    pub port: u16,
    /// Stop the current owner without asking (still subject to the safety policy).
    #[arg(short, long)]
    pub yes: bool,
    /// Kill the owner immediately instead of gracefully.
    #[arg(short, long)]
    pub force: bool,
    /// If the port can't be freed safely, use the next free port instead.
    #[arg(long)]
    pub fallback: bool,
    /// Grace period before escalating to SIGKILL.
    #[arg(short, long, default_value = "5s", value_parser = holdmap_activity::timefmt::parse_duration)]
    pub timeout: Duration,
    /// Name of the environment variable to set (default PORT).
    #[arg(long, default_value = "PORT")]
    pub env: String,
    /// The command to run.
    #[arg(last = true, required = true)]
    pub command: Vec<String>,
}

pub(crate) fn parse_port(s: &str) -> Result<u16, String> {
    let s = s.trim().trim_start_matches(':');
    match s.parse::<u16>() {
        Ok(0) | Err(_) => Err(format!("`{s}` is not a valid port (1–65535)")),
        Ok(p) => Ok(p),
    }
}

fn parse_range(s: &str) -> Result<(u16, u16), String> {
    holdmap_core::parse_range(s).ok_or_else(|| format!("`{s}` is not a range like 3000-3999"))
}

/// Write `holdmap.1` plus one `holdmap-<command>.1` page per subcommand into `dir`.
fn write_man_pages(dir: &std::path::Path) -> anyhow::Result<u8> {
    fn generate(cmd: clap::Command, dir: &std::path::Path) -> std::io::Result<()> {
        for child in cmd.get_subcommands().filter(|child| !child.is_hide_set()) {
            generate(child.clone(), dir)?;
        }
        let man = clap_mangen::Man::new(cmd);
        let path = dir.join(man.get_filename());
        let mut file = holdmap_core::util::create_private(&path)?;
        man.render(&mut file)?;
        std::io::Write::flush(&mut file)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // Generated manuals contain public documentation, and installers expect
            // them to be readable. Set permissions on the checked descriptor only.
            file.set_permissions(std::fs::Permissions::from_mode(0o644))?;
        }
        Ok(())
    }
    std::fs::create_dir_all(dir)?;
    let mut cmd = Cli::command().disable_help_subcommand(true);
    cmd.build();
    generate(cmd, dir)?;
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "1") {
            println!(
                "{}",
                holdmap_core::util::printable(&path.display().to_string())
            );
        }
    }
    Ok(exit::OK)
}

/// Copy a legacy `PORTWISE_*` env var into `HOLDMAP_*` when the new name is unset.
fn adopt_legacy_env(new: &str, old: &str) {
    if std::env::var_os(new).is_none() {
        if let Some(v) = std::env::var_os(old).filter(|v| !v.is_empty()) {
            // SAFETY: single-threaded before any other threads; only sets our own env keys.
            unsafe { std::env::set_var(new, v) };
        }
    }
}

/// `holdmap 3000` (or `holdmap :3000`) is what someone with a "port already in use" error types
/// first, so a lone port number means `holdmap explain <port>` instead of a clap error.
fn with_port_shorthand(args: Vec<std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    let port = match args.as_slice() {
        [_, arg] => arg
            .to_str()
            .filter(|a| !a.starts_with('-'))
            .and_then(|a| parse_port(a).ok()),
        _ => None,
    };
    let Some(port) = port else { return args };
    vec![args[0].clone(), "explain".into(), port.to_string().into()]
}

fn main() -> ExitCode {
    adopt_legacy_env("HOLDMAP_HOME", "PORTWISE_HOME");
    adopt_legacy_env("HOLDMAP_COLOR", "PORTWISE_COLOR");
    adopt_legacy_env("HOLDMAP_TRACE", "PORTWISE_TRACE");
    adopt_legacy_env("HOLDMAP_EDITOR", "PORTWISE_EDITOR");
    // Behave like a well-mannered Unix filter: `holdmap list --json | head` must not print
    // "Broken pipe" errors.
    #[cfg(unix)]
    // SAFETY: restoring the default disposition of SIGPIPE before any threads are spawned.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse_from(with_port_shorthand(std::env::args_os().collect()));
    style::init(cli.color);
    let docker = !cli.no_docker;
    let result = match cli.command {
        None => {
            if std::io::stdout().is_terminal() && std::io::stdin().is_terminal() {
                tui::run(docker)
            } else {
                commands::list(&ListArgs::default(), docker)
            }
        }
        Some(Command::List(a)) => commands::list(&a, docker),
        Some(Command::Inspect(a)) => commands::inspect(&a, docker),
        Some(Command::Explain(a)) => commands::explain(&a, docker),
        Some(Command::Stop(a)) => commands::stop(&a, docker),
        Some(Command::Kill(mut a)) => {
            a.force = true;
            commands::stop(&a, docker)
        }
        Some(Command::FreePort(a)) => commands::free_port(&a, docker),
        Some(Command::Wait(a)) => commands::wait(&a),
        Some(Command::Run(a)) => commands::run(&a, docker),
        Some(Command::Graph(a)) => graph::run(&a, docker),
        Some(Command::Agents(a)) => agents::run(&a, docker),
        Some(Command::Activity(a)) => activity::run(&a),
        Some(Command::Analyzers(a)) => analyzers::run_analyzers(&a, docker),
        Some(Command::Insights(a)) => analyzers::run_insights(&a),
        Some(Command::Needs(a)) => needs::run(&a, docker),
        Some(Command::Worktrees(a)) => worktrees::run(&a, docker),
        Some(Command::Changes(a)) => changes::run(&a),
        Some(Command::Watch(a)) => watch::run(&a, docker),
        Some(Command::Pin(a)) => state::pin(&a, true),
        Some(Command::Unpin(a)) => state::pin(
            &state::PinArgs {
                port: a.port,
                label: None,
            },
            false,
        ),
        Some(Command::Pins { json }) => state::pins(json, docker),
        Some(Command::History(a)) => state::history_cmd(&a),
        Some(Command::Restart(a)) => state::restart(&a, docker),
        Some(Command::Open(a)) => state::open(&a),
        Some(Command::Up(a)) => stack::up(&a, docker),
        Some(Command::Down(a)) => stack::down(&a, docker),
        Some(Command::Status(a)) => stack::status(&a, docker),
        Some(Command::Init(a)) => match a.shell {
            Some(sh) => {
                print!("{}", shell::script(sh));
                Ok(exit::OK)
            }
            None => stack::init_project(a.force, a.print, docker),
        },
        Some(Command::Hint { command, .. }) => shell::hint(&command, docker),
        Some(Command::Ssh(a)) => remote::run(&a),
        Some(Command::Tui) => tui::run(docker),
        Some(Command::Mcp { record_activity }) => activity::mcp(record_activity),
        Some(Command::Completions { shell }) => {
            clap_complete::generate(
                shell,
                &mut Cli::command(),
                "holdmap",
                &mut std::io::stdout(),
            );
            Ok(exit::OK)
        }
        Some(Command::Man { out_dir: None }) => {
            let man = clap_mangen::Man::new(Cli::command());
            man.render(&mut std::io::stdout())
                .map(|_| exit::OK)
                .map_err(anyhow::Error::from)
        }
        Some(Command::Man { out_dir: Some(dir) }) => write_man_pages(&dir),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.kind() == std::io::ErrorKind::BrokenPipe)
            {
                return ExitCode::from(exit::OK);
            }
            let mut said = e.to_string();
            eprintln!(
                "{} {}",
                style::paint("error:", style::S::BoldRed),
                holdmap_core::util::printable(&said)
            );
            for cause in e.chain().skip(1) {
                // Context often already quotes its cause ("can't read x: denied"); say it once.
                let text = cause.to_string();
                if said.contains(&text) {
                    continue;
                }
                eprintln!(
                    "  {} {}",
                    style::dim("caused by:"),
                    holdmap_core::util::printable(&text)
                );
                said = text;
            }
            ExitCode::from(
                if e.downcast_ref::<project_policy::ProtectionRefusal>()
                    .is_some()
                {
                    exit::BLOCKED
                } else {
                    exit::ERROR
                },
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn port_parsing() {
        assert_eq!(parse_port(":3000"), Ok(3000));
        assert!(parse_port("0").is_err());
        assert!(parse_port("99999").is_err());
    }

    #[test]
    fn a_lone_port_number_means_explain() {
        let args = |list: &[&str]| {
            list.iter()
                .map(std::ffi::OsString::from)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            with_port_shorthand(args(&["holdmap", "3000"])),
            args(&["holdmap", "explain", "3000"])
        );
        assert_eq!(
            with_port_shorthand(args(&["holdmap", ":8080"])),
            args(&["holdmap", "explain", "8080"])
        );
        for untouched in [
            &["holdmap"][..],
            &["holdmap", "list"],
            &["holdmap", "0"],
            &["holdmap", "99999"],
            &["holdmap", "3000", "--json"],
            &["holdmap", "-3000"],
        ] {
            assert_eq!(with_port_shorthand(args(untouched)), args(untouched));
        }
    }
}
