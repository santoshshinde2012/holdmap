<p align="center">
  <img src="apps/desktop/assets/icon.png" width="88" alt="holdmap routed H logo" />
</p>

<h1 align="center">holdmap</h1>

<p align="center">
  <b>See which agent, tool or app holds every port, what each agent is set up with, and stop only what you mean to.</b><br/>
  CLI · TUI · desktop and tray app · MCP server, all on one Rust core. macOS, Linux and Windows.
</p>

<p align="center">
  <a href="https://santoshshinde2012.github.io/holdmap/"><b>Website</b></a> ·
  <a href="https://santoshshinde2012.github.io/holdmap/#demo">Live demo</a> ·
  <a href="https://santoshshinde2012.github.io/holdmap/docs/">Guide</a> ·
  <a href="#install">Install</a> ·
  <a href="#quick-start">Quick start</a>
</p>

<p align="center">
  <a href="https://github.com/santoshshinde2012/holdmap/actions/workflows/ci.yml"><img src="https://github.com/santoshshinde2012/holdmap/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI" /></a>
  <a href="https://github.com/santoshshinde2012/holdmap/releases/latest"><img src="https://img.shields.io/github/v/release/santoshshinde2012/holdmap?label=latest%20release" alt="Latest published release" /></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License: MIT OR Apache-2.0" /></a>
  <a href="https://buymeacoffee.com/santoshshin"><img src="https://img.shields.io/badge/buymeacoffee-black?style=for-the-badge&logo=buymeacoffee&logoColor=white" alt="Buy Me a Coffee" /></a>
</p>

<p align="center">

[![M8ven Score](https://m8ven.ai/badge/mcp/santoshshinde2012-holdmap-1nt5m9?v=2e07decd96f11735565e5b1746856acf)](https://m8ven.ai/mcp/santoshshinde2012-holdmap-1nt5m9?s=readme)

</p>

<p align="center">
  <img src="docs/screenshots/desktop-home-cards-light.png" width="860" alt="holdmap Home as Cards: each agent with its projects, ports, MCP servers and skills, and a Needs you list with leftover processes and findings (sample data)" />
</p>

<p align="center">
  <img src="docs/screenshots/desktop-agent-details-light.png" width="420" alt="Agent details for Claude Code: RAM, sandbox access, ports and links into MCP & skills, Flow and Security (sample data)" />
  <img src="docs/screenshots/desktop-security-findings-light.png" width="420" alt="Agents → Security: open findings by severity, last scan and coverage, plus the supply-chain and remote MCP note (sample data)" />
</p>

<p align="center">
  <img src="docs/screenshots/desktop-capability-inline-light.png" width="420" alt="MCP & skills: a skill card opens its details in the right sidebar, with Scan with… (sample data)" />
  <img src="docs/screenshots/desktop-security-analyzers-light.png" width="420" alt="Agents → Security → Analyzers: cards with publisher, what each checks, on/off or installed state and one action; all off by default (sample data)" />
</p>

## Features

- **Who owns the port.** The process, command, folder, project, git branch, worktree and
  framework, or the Docker / Podman / OrbStack container, and why the port is busy.
- **Safe stops.** Review the plan, stop the whole dev-server tree gracefully (SIGTERM, then
  SIGKILL) and check that the port is free. System processes, shells, IDEs and agent hosts
  are protected.
- **Your agents.** Claude Code, Codex, Cursor, Grok Build, Copilot, Gemini CLI, Antigravity
  CLI, Windsurf, Aider and more: folders, child tools, ports, connections, CPU, memory,
  isolation (`host`, `seatbelt`, `container`, `microvm`, or `unknown`) and access. Memory
  shows the process-table total plus the private, shared, compressed and virtual counters
  the OS actually exposes, or **unknown** with a reason. Every fact is marked as seen,
  inferred or unknown. The agent details screen shows who it is and the ports it serves,
  and opens MCP & skills, Flow and Security for that agent. You can stop just the services
  an agent started.
- **Worktrees.** Git worktrees are grouped under their main repository from git metadata
  only. Ports, agents and containers show the repo and worktree name. **Needs you** reports
  a port claimed by two worktrees of the same repo, leftover worktree servers, and orphaned
  MCP servers or subagents whose parent agent exited. Shared long-running MCP daemons stay
  protected. The same list is on Home, Ports, the tray, the TUI Needs view,
  `holdmap worktrees` and MCP `list_worktrees`.
- **MCP servers and skills (opt-in).** How each MCP server launches and whether it's pinned
  or running, plus skills, permission rules and instruction files, and the user, project and
  local paths those files live in (counts, sizes and times, not bodies). Unpinned `npx`/`uvx`
  launches and `:latest` image tags are flagged with who launches them. Remote servers show
  HTTPS vs HTTP, localhost vs remote, Streamable HTTP vs legacy SSE, and auth presence from
  header names only. holdmap reads names only, never values or file bodies, never starts an
  MCP server, and never contacts a remote endpoint. Needs you also flags repo-scoped hooks,
  project MCP auto-approval, API base-URL key names, permission-bypass modes, non-loopback
  local AI daemons and agent HTTP servers, and shell-wrapped or shadowed MCP launches.
- **Analyzers (opt-in).** Scan skills and MCP packages with SkillSpector, the built-in OSV.dev
  lookup and Unicode smuggling check, presets (Cisco Skill Scanner, OSV-Scanner, Trivy, Bandit) or any MCP server. Each one
  stays off until you approve exactly what it gets, and runs on a copy in a sandbox. The Unicode
  check reports path, line, character class and count only. Install
  pinned analyzers from the app after a consent step, follow runs in a progress dock, and
  review results by agent, folder and source path, exported as JSON, SARIF, CSV or Markdown.
  Add any MCP server in three steps: source, tools, review.
- **Home, maps and graphs.** Home is one card per agent, with a **Needs you** list, a short
  **What changed** timeline, and project stacks from `.holdmap.toml`. The Agents map is the
  spatial picture. The service graph shows clusters and connections, and agent flow shows who
  talks to whom.
- **Menu bar and tray widgets.** Small menu-bar items on macOS like a system
  monitor's (agents, what needs you, their CPU, dev servers, a CPU line or per-agent bars) and a
  badge on every OS. A click opens a numbered panel: agents, RAM and CPU, then Ports, Network,
  Needs and Dev. Choosing a count scrolls to that reading, and each top agent shows its share of
  the RAM. Needs you, dev servers and the activity charts stay. macOS, Windows and Linux. A fixed
  toolbar keeps **Open holdmap**, **Quick settings**, **Refresh** and **Quit** within reach while
  readings scroll; stops still open the reviewed plan.
- **Local capture.** Records only the holdmap window to MP4/GIF, plus PNG snapshots, of the whole window or a part you choose. Other apps and your desktop are never captured. Nothing is uploaded.
- **Scriptable.** Every read command takes `--json`. holdmap has no product analytics.

## Architecture

![holdmap architecture: interfaces on one Rust core, with opt-in analyzers and recording](docs/diagrams/system-architecture.svg)

<details>
<summary>Mermaid source</summary>

```mermaid
---
config:
  theme: base
  look: classic
  htmlLabels: false
  themeVariables:
    darkMode: false
    background: "#ffffff"
    primaryColor: "#DBEAFE"
    primaryTextColor: "#172554"
    primaryBorderColor: "#2563EB"
    tertiaryColor: "#ffffff"
    textColor: "#0F172A"
    lineColor: "#475569"
    edgeLabelBackground: "#ffffff"
    clusterBkg: "#ffffff"
    clusterBorder: "#94A3B8"
  flowchart:
    wrappingWidth: 220
---
flowchart TB
  accTitle: holdmap architecture
  accDescr: The CLI, TUI, desktop app and MCP server share holdmap-core, which scans the operating system, builds the agent inventory, plans stops and executes reviewed ones. Opt-in analyzers scan the inventory's skills and MCP packages in a sandbox. Opt-in local recording collects reported agent activity.

  subgraph UI["Interfaces"]
    direction LR
    CLI["CLI<br/>holdmap-cli"]
    TUI["TUI<br/>holdmap-cli"]
    DESKTOP["Desktop + tray<br/>Svelte + Tauri"]
    MCP["MCP server<br/>holdmap-mcp"]
    CLI ~~~ TUI ~~~ DESKTOP ~~~ MCP
  end

  subgraph CORE["holdmap-core"]
    direction LR
    SCAN["Scan<br/>ports, processes, containers"]
    AGENTS["Agents<br/>tools, folders, MCP + skills"]
    PLAN["Plan<br/>ownership + protection"]
    EXEC["Executor<br/>identity rechecks"]
    SCAN --> AGENTS
    SCAN --> PLAN --> EXEC
  end

  subgraph OPT["Opt-in"]
    direction TB
    ANALYZERS["holdmap-analyzers<br/>sandboxed scanners"]
    ACTIVITY["holdmap-activity<br/>local recording"]
  end

  OS["macOS · Linux · Windows"]

  UI --> CORE
  UI --> OPT
  ANALYZERS -->|skills + packages| AGENTS
  CORE -->|reads, reviewed stops| OS

  classDef surface fill:#DBEAFE,stroke:#2563EB,color:#172554,stroke-width:1.5px
  classDef domain fill:#EDE9FE,stroke:#7C3AED,color:#2E1065,stroke-width:1.5px
  classDef safety fill:#FEF3C7,stroke:#D97706,color:#451A03,stroke-width:1.5px
  classDef data fill:#CCFBF1,stroke:#0F766E,color:#134E4A,stroke-width:1.5px
  class CLI,TUI,DESKTOP,MCP surface
  class SCAN,AGENTS domain
  class PLAN,EXEC safety
  class ANALYZERS,ACTIVITY,OS data
  style UI fill:#ffffff,stroke:#94A3B8
  style CORE fill:#ffffff,stroke:#94A3B8
  style OPT fill:#ffffff,stroke:#94A3B8
```

</details>

All process decisions live in `holdmap-core`, so every interface applies the same rules.
See [docs/architecture.md](docs/architecture.md) for details.

## Install

<!-- source-version marker checked by scripts/check-versions.sh; download links follow published releases. -->
<!-- x-release-please-start-version -->
Source version: **0.15.0**.
<!-- x-release-please-end -->
Downloads come from the [latest published release](https://github.com/santoshshinde2012/holdmap/releases/latest),
and `main` can be ahead of it ([changelog](CHANGELOG.md)).

**CLI, TUI and MCP server, macOS and Linux**

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/santoshshinde2012/holdmap/releases/latest/download/holdmap-installer.sh | sh
```

**CLI, TUI and MCP server, Windows (PowerShell)**

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/santoshshinde2012/holdmap/releases/latest/download/holdmap-installer.ps1 | iex"
```

The binary goes to `~/.local/bin` (`%USERPROFILE%\.local\bin` on Windows). If that folder isn't
on your `PATH` yet, the installer adds it: open a new terminal.

**Desktop app.** Download the latest installer, or pick one on the [website](https://santoshshinde2012.github.io/holdmap/#install):

| Platform | Download |
|---|---|
| macOS, Apple silicon | [Download .dmg](https://github.com/santoshshinde2012/holdmap/releases/latest/download/holdmap-macos-arm64.dmg) |
| macOS, Intel | [Download .dmg](https://github.com/santoshshinde2012/holdmap/releases/latest/download/holdmap-macos-x64.dmg) |
| Windows x64 | [Download .msi](https://github.com/santoshshinde2012/holdmap/releases/latest/download/holdmap-windows-x64.msi) · [Download setup .exe](https://github.com/santoshshinde2012/holdmap/releases/latest/download/holdmap-windows-x64-setup.exe) |
| Linux x64 | [Download .AppImage](https://github.com/santoshshinde2012/holdmap/releases/latest/download/holdmap-linux-x64.AppImage) · [Download .deb](https://github.com/santoshshinde2012/holdmap/releases/latest/download/holdmap-linux-x64.deb) · [Download .rpm](https://github.com/santoshshinde2012/holdmap/releases/latest/download/holdmap-linux-x64.rpm) |

macOS builds are ad-hoc signed and Windows installers are unsigned, so see
[first open](https://santoshshinde2012.github.io/holdmap/docs/desktop/#first-open). Every release
has SHA-256 checksums and build provenance
(`gh attestation verify FILE --repo santoshshinde2012/holdmap`). Linux ARM64 gets the CLI only.

**From source** (Rust 1.95+): `cargo install --locked --path crates/holdmap-cli`.

## Quick start

```sh
holdmap list                    # every listening port, grouped by kind
holdmap explain 3000            # who holds it, why, and what to do (or just: holdmap 3000)
holdmap stop 3000 --dry-run     # show exactly what a stop would do
holdmap stop 3000               # stop it gracefully, then check the port is free
holdmap run -p 3000 -- npm run dev   # free 3000, then start your server on it
holdmap agents                  # running agents and tools
holdmap agents --capabilities   # add their MCP servers and skills (opt-in)
holdmap worktrees               # git worktrees, collisions and leftover servers
holdmap needs                   # the same Needs you list as Home
holdmap                         # interactive TUI (Shift+Tab opens Agents)
```

**MCP server.** Add holdmap to Claude Desktop or Cursor (`~/.cursor/mcp.json`):

```json
{ "mcpServers": { "holdmap": { "command": "holdmap", "args": ["mcp"] } } }
```

The server speaks MCP `2026-07-28` (`server/discover` and per-request `_meta`) and earlier
versions. Stops over MCP always preview first and need a one-use `confirmation_id`. Protected
processes are never stopped. See the [MCP guide](https://santoshshinde2012.github.io/holdmap/docs/mcp/)
and [`server.json`](server.json) for the MCP Registry.

**Tool annotations.** All 22 tools set `readOnlyHint`, `destructiveHint`, `idempotentHint` and
`openWorldHint`. Only `stop_port` and `stop_agent_ports` are destructive. `list_worktrees` and
`suggest_ports_for_worktree` are read-only. See
[`catalog.rs`](crates/holdmap-mcp/src/catalog.rs) for the hints and
[`schemas.rs`](crates/holdmap-mcp/src/schemas.rs) for input and output schemas.

**Shell hook.** Add `eval "$(holdmap init zsh)"` to `~/.zshrc` (also `bash`, `fish`, `powershell`)
and a failed "port in use" command tells you who holds the port.

## CLI

<details>
<summary>All commands</summary>

| Purpose | Commands |
|---|---|
| Look | `holdmap list`, `holdmap inspect`, `holdmap explain`, `holdmap graph`, `holdmap agents`, `holdmap worktrees`, `holdmap needs`, `holdmap changes`, `holdmap watch`, `holdmap ssh HOST` |
| Act | `holdmap stop`, `holdmap kill`, `holdmap restart`, `holdmap run`, `holdmap open` |
| Ports | `holdmap free-port --near 3000`, `holdmap wait 5432 --timeout 30s` |
| Projects | `holdmap up`, `holdmap down`, `holdmap status`, `holdmap init` |
| Remember | `holdmap pin`, `holdmap unpin`, `holdmap pins`, `holdmap history` |
| Analyzers | `holdmap analyzers list`, `holdmap analyzers show`, `holdmap analyzers approve`, `holdmap analyzers revoke`, `holdmap analyzers run`, `holdmap analyzers history`, `holdmap analyzers skills`, `holdmap analyzers quality`, `holdmap analyzers trust`, `holdmap analyzers untrust`, `holdmap analyzers risks`, `holdmap analyzers schedule`, `holdmap analyzers auto`, `holdmap analyzers add`, `holdmap analyzers presets`, `holdmap analyzers servers`, `holdmap analyzers tools`, `holdmap analyzers map`, `holdmap analyzers remove`, `holdmap analyzers key set`, `holdmap analyzers key delete` |
| Analyzer catalog | `holdmap analyzers catalog`, `holdmap analyzers catalog status`, `holdmap analyzers catalog fetch`, `holdmap analyzers catalog import`, `holdmap analyzers catalog accept`, `holdmap analyzers catalog reject` |
| Findings | `holdmap insights`, `holdmap insights review`, `holdmap insights snooze`, `holdmap insights reopen` |
| Recording | `holdmap activity serve`, `holdmap activity setup`, `holdmap activity snapshot`, `holdmap activity hook` |
| Integrate | `holdmap tui`, `holdmap mcp`, `holdmap completions zsh`, `holdmap man` |

</details>

Exit codes: `0` ok, `1` busy, not found or timed out, `2` error, `3` blocked by the safety
policy, `4` needs elevation. Every flag is in the [CLI reference](docs/cli.md).

## Safety

- **Plan first.** Every stop is a plan you can review (`--dry-run`). The desktop and MCP bind
  execution to a one-use preview and refuse it if the effects changed.
- **The right target.** holdmap stops the dev-server tree root so nothing respawns, and goes
  through Docker, systemd, pm2 or brew for managed services.
- **Protected processes.** OS processes and holdmap itself can never be stopped. Shells,
  terminals, IDEs and agent hosts need an explicit override (never available over MCP).
  Identity and protection are checked again right before each signal.
- **Private by default.** Credentials in commands are redacted, state files are private
  (`0600`/`0700` on Unix), and agent inventory, analyzers and recording are all opt-in and local.

See [SECURITY.md](SECURITY.md) for the full model, limits and how to report a vulnerability.

## Benchmarks & evaluation

Historical baseline measured with source version **0.9.0** on a Linux VM (8 vCPU Xeon,
Debian 13); download sizes below are from **v0.9.0**, not the current release.
A Mac or Windows PC will differ, so rerun the scripts on yours. Details, the environment and how to reproduce are in
[docs/benchmarks.md](docs/benchmarks.md).

| Measurement | Result |
| --- | --: |
| CLI startup (`holdmap --version`), median | 1.2 ms, 4.7 MiB peak RSS |
| `holdmap list --json` with 127 / 1,027 / 5,027 listening ports, median | 47 / 45 / 189 ms |
| Peak RSS at 5,027 ports | 36.5 MiB |
| Analyzer overhead per skill (staging copy, sandbox, parsing) | 36–41 ms |
| CLI download (macOS / Linux / Windows) | 1.6–2.8 MiB |
| Desktop installer (`.dmg`, `.msi`, `.deb`) | 5.9–6.9 MiB |

Analyzer and preset detection on 17 labelled fixture skills, findings at medium or above:

| Analyzer | Precision | Recall |
| --- | --: | --: |
| Trivy secrets | 1.00 | 1.00 |
| Bandit | 1.00 | 0.80 |
| OSV-Scanner | 1.00 | 1.00 |
| Cisco Skill Scanner | 0.67 | 1.00 |
| SkillSpector (`--no-llm`) | 1.00 | 0.92 |

Two fixtures ship a `.bandit` or `.trivyignore` that hides their problem. Run directly, those
scanners report nothing. Through holdmap, which leaves the files out of the copy, both
problems are found. The set is small and hand-made: it checks the pipeline, not how good the
scanners are on real skills.

## Docs

| Guide | What it covers |
|---|---|
| [Getting started](https://santoshshinde2012.github.io/holdmap/docs/) | Install, first commands and recipes |
| [Agents, tools and apps](https://santoshshinde2012.github.io/holdmap/docs/agents/) | Agent inventory, worktrees, isolation, MCP and skills, flow and recording |
| [Analyzers](https://santoshshinde2012.github.io/holdmap/docs/analyzers/) | Opt-in scanners, presets, sandboxes, supply-chain watch and findings |
| [Analyzers, end to end](docs/analyzers.md) | Steps to follow, a 3-minute demo and every screen |
| [Desktop app](https://santoshshinde2012.github.io/holdmap/docs/desktop/) | Home cards, tray widgets, quick settings, capture and first open |
| [What's new](https://santoshshinde2012.github.io/holdmap/docs/whats-new/) | Published release highlights and how to upgrade |
| [MCP for AI agents](https://santoshshinde2012.github.io/holdmap/docs/mcp/) | Client setup, `2026-07-28`, worktree tools and stop confirmation |
| [Project stacks](https://santoshshinde2012.github.io/holdmap/docs/projects/) | `.holdmap.toml`, `holdmap up` and `down` |
| [Troubleshooting](https://santoshshinde2012.github.io/holdmap/docs/troubleshooting/) | PATH, hidden ports, updates, environment variables and uninstalling |
| [CLI reference](docs/cli.md) | Every command and flag |
| [Architecture](docs/architecture.md) | How the crates, desktop app and MCP server fit together |
| [Agent flow](docs/agent-flow.md) | Local recording: providers, privacy and bounds |
| [Benchmarks and evaluation](docs/benchmarks.md) | Measured speed, memory, sizes and analyzer detection, and how to reproduce them |
| [Contributing](CONTRIBUTING.md) | Setup, checks, conventions and releases |
| [Changelog](CHANGELOG.md) | Every release |

## License

Dual-licensed under [Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option. Unless
you state otherwise, any contribution you submit is dual-licensed the same way. The desktop app
bundles Inter and JetBrains Mono under the SIL Open Font License 1.1.
