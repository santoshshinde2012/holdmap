# Security policy

holdmap inspects other processes and can stop them, so security reports are handled first.

## Reporting a vulnerability

**Please don't open a public issue.** Report it privately through GitHub's
[private vulnerability reporting](https://github.com/santoshshinde2012/holdmap/security/advisories/new)
(the **Security** tab → **Report a vulnerability**). Include the holdmap version
(`holdmap --version`), your OS, the affected surface (CLI, TUI, desktop app or MCP server), the
steps to reproduce and the impact. Fixes for the latest release and `main` are published as soon
as they're ready, with credit unless you'd rather stay anonymous.

## Supported versions

Security fixes target the
[latest published release](https://github.com/santoshshinde2012/holdmap/releases/latest) and `main`.

## Scope

Local machine shutdown from the desktop app is also in scope. It requires a trusted
main webview and a one-use confirmation that expires after 60 seconds. The backend uses
fixed OS commands without shell interpolation, force flags, elevation or remote targets.
Linux requires systemd support for explicit inhibitor checks (248 or newer). macOS may
request Automation permission. Windows uses the OS system directory and a zero timeout
without the force flag. Unsaved work can still be lost; users must save before confirming.
An accepted or uncertain request prevents further shutdown requests until the app fully
quits and reopens. Closing the dialog does not cancel an accepted OS request. The public
browser demo has no native shutdown capability.

Anything that breaks the [safety model](README.md#safety) is in scope: holdmap signalling a
process it shouldn't (a protected process, another user's process, the wrong process after PID
reuse, or anything outside the confirmed plan), the MCP server stopping something it must refuse,
command injection (for example through `holdmap ssh` host names or restart commands from history),
leaking data beyond what the user asked to see (for example a password from a command line
showing up unredacted), or the desktop webview bypassing native target checks or its local-only
capabilities. The main window's capability permits only event listen/unlisten and
window dragging. Its own native commands separately validate operations such as stops,
restarts and opening known folders. What a user can already do with their own permissions is
out of scope.

## What holdmap does to stay safe

- Stop plans retain their original effects. Desktop confirmation handles are one-use, expire
  after five minutes and are limited to 128 pending previews. Execution binds the target and
  options to that preview, compares a fresh plan with `ActionPlan::same_effects`, and rejects
  changed owners or effects. Agent bulk dialogs preview every queued plan. Native immediate
  batches accept at most 32 distinct exact TCP/UDP listeners in normal stop mode; every
  one-use handle, current-account process identity and agent membership is checked against
  one fresh scan before any effect. Execution retains those plans so several listeners
  released by one child exit can all be verified. A failed effect, occupied port or history
  write halts the remaining batch; earlier completed stops are reported and cannot be rolled
  back automatically.
  Repeated supervisor commands reuse an earlier successful batch effect only when the
  executable, argument array and guard PID/start token match exactly. Each target keeps
  its own port verification and records history from the original reviewed plan.
- The shared executor checks process identity and current hard/soft protection before the
  initial signal and escalation. Soft protection requires an explicit authorization carried
  in the plan; hard protection cannot be overridden. Supervisor commands recheck current
  owner protection too, and targets use verified PM2 IDs or validated exact service names.
- MCP executing stops require a session-local, one-use `confirmation_id` from a dry-run preview
  and unchanged target/options and effects. Stop tools preview by default; the session retains
  at most 32 previews for five minutes. Bulk agent stops validate all captured plans and the
  matching agent selection before any action. Agent ports are scoped to their TCP/UDP protocol.
  Process and supervisor effects require verified current-account ownership; unknown or foreign
  accounts are refused even when a supervisor plan otherwise appears low risk. Handles bind
  effects rather than prove human
  consent; the MCP client remains responsible for obtaining authorization. MCP has no
  protected-process override.
  MCP stop results preserve actual process success/free status when restart history cannot
  be saved, return a tool error with structured reports, and halt remaining batch effects.
  Immediate, scheduled and MCP batches share the core's exact successful supervisor-command
  reuse rule while retaining every port verification and original history plan.
- Command and error displays conservatively redact recognized credentials, including URL
  credentials, encoded query keys, authorization/cookie headers, nested JSON values and
  distinctive 2026 token prefixes (`sk-ant-`, `sk-proj-`, `xai-`, `ghp_`, `AKIA`, JWTs and
  similar). Ordinary paths and flags stay unchanged. Raw
  commands remain available only where execution needs them, including restart history.
  Human terminal output makes untrusted escape/control sequences inert; JSON retains its
  structured metadata.
  HTTP status/header/title metadata uses the same policy before clipping and serialization.
  Credential-bearing URL fragment parameters and recognized credentials embedded in
  namespaced recording labels are filtered as well.
- History/config reads and writes check regular files and reject link redirection. Unix state
  directories/files use `0700`/`0600`; reads require account ownership and reject files writable
  by other accounts. Writes use exclusive temporary files and directory-relative operations.
  Windows rejects final reparse points and extra hard links, but inherits the chosen directory's
  ACLs: it does not install or verify an account-exclusive DACL. Use an account-controlled
  profile directory or a private `HOLDMAP_HOME`. State updates serialize within the process
  and acquire a checked cross-process lock with a five-second acquisition timeout on every
  supported OS. Configuration is limited to 1 MiB; oversized saves fail before replacing
  existing settings. History reads inspect only the newest 64 MiB and at most 5,000 valid entries;
  writes enforce the same retention bounds and reject entries larger than 1 MiB. A restart
  refuses a recorded working directory that is relative, missing or no longer a directory.
  Desktop restart requests identify the stored port, protocol and original process; ambiguous
  recordings are refused. Original Windows shell syntax stays in private history and is omitted
  from exports; older shell recordings without that syntax cannot be safely replayed.
  Settings updates and history appends fail without replacing existing files when checked
  reads are invalid, untrusted or unavailable. Native history/settings reads expose those
  failures; their file I/O and lock waits run off the UI thread. A history-save failure is
  distinct from the process-stop result and prevents automatic restart or further batch
  dispatch. CLI JSON includes an optional `history_error` and returns exit code 2 in that
  case; the desktop retains the actual success/free status alongside its recording warning.
- Executable launches use argument arrays. Project shell commands and recorded Windows
  `cmd.exe` commands preserve their authorized shell syntax. Stack
  files are checked and read through the same handle. On Unix they must belong to the current
  account or root and must not be group/world writable; Windows relies on the checkout's ACLs.
  Stack files are limited to 1 MiB and 512 services; `ready_timeout_s` must be 1–3,600 seconds.
  CLI and terminal UI actions enforce the nearest project's protected ports against all known
  process-tree, container and service effects, reloading the policy and socket ownership after
  confirmation. Invalid or untrusted project files block those actions. Explicit stack files add
  their protections; only CLI `stop`/`kill --allow-protected` overrides this project policy.
  Desktop and MCP use the shared process policy without loading CLI project settings.
  CLI project-file creation and forced exports reject link redirection before truncation.
  Diagnostic startup log tails read at most 64 KiB, reject redirected or nonregular files,
  and redact recognized credentials. Saved service logs still contain the command's output.
- The desktop's strict CSP and local-only capabilities constrain the webview. Native openers
  construct localhost URLs or resolve folders through a fresh scan, and agent paths must belong
  to the current report. Untrusted process and HTTP text renders as text, not HTML. The website
  demo uses sample data through the same UI and has no native process access.
  Every first-party IPC command also passes a shared trusted-main-webview gate before
  argument decoding or dispatch, including scans, settings, history, restart and updater
  installation. Both the window and webview must be `main`, with the packaged local origin
  or, in debug builds, the configured development origin. Tauri's own capability checks
  remain responsible for plugin permissions and the requesting frame's origin.
- MCP stdio frames are limited to 1 MiB excluding the newline; legacy batches are limited to
  64 messages. Oversized input is rejected before dispatch, and an oversized frame is drained
  completely so it cannot become a later valid request. HTTP probe paths reject request/header
  injection; captured command output is bounded to 4 MiB per stream with a deadline.
  Container-runtime HTTP responses are limited to 4 MiB including framing, with 64 KiB
  headers/trailers; malformed, truncated and ambiguous framing is rejected. Unix/TCP
  connect, writes and reads share a request deadline. DNS callers wait within that deadline,
  while uncancellable OS lookups use at most four outstanding workers. Windows named-pipe
  open callers share the request deadline and allow at most four outstanding OS open workers;
  handles returned after a timeout are closed. An OS open has no guaranteed cancellation,
  so its worker may remain blocked while later requests fail promptly at the worker limit.
  Once connected, nonblocking pipe reads and writes share the same deadline.
- No product analytics are implemented. Optional agent recording
  accepts explicitly configured local metadata through a token-authenticated loopback endpoint
  and retains at most 1,000 spans in memory. Prompts, tool inputs/results and unrelated fields
  are discarded before retention;
  identifiers are pseudonymized. Source labels are sanitized, not guaranteed secret-free.
  Status/snapshot/errors exclude the token, and recording has no process-action authority.
  The recording client rejects batches above 256 records before encoding and caps encoding
  at 256 KiB, including JSON escaping, before opening a connection. The loopback collector
  accepts only `Host` values for the bound port (`127.0.0.1`, `localhost` or `[::1]`),
  requires `Content-Type: application/json`, rejects any `Origin`, and compares the bearer
  token in constant time. Missing or non-loopback `Host` values are refused.
  See [agent flow bounds and privacy](docs/agent-flow.md#privacy-security-and-bounds).
  Holdmap's other network operations are localhost probes, SSH to
  named hosts, and desktop update checks against GitHub Releases. Project commands and SSH
  configuration retain the user's own authority.
- Releases use immutable action SHAs and scoped tokens, SHA-256 checksums and build provenance
  (`gh attestation verify <file> -R santoshshinde2012/holdmap`).
  Signed desktop release artifacts are verified against the configured public key and their
  authenticated version before upload; one final job publishes the complete updater index.
  Configured desktop updates require the signed version to match the announced version,
  allow one installation at a time, and time out manifest requests after 30 seconds and
  downloads after 10 minutes. Installation work runs
  off the async workers; its concurrency guard remains held until installation finishes.

## Analyzers

Analyzers are opt-in and off until the user approves a permissions sheet built from the real
inventory: the folders or package versions, the exact command, network hosts and what is sent,
environment variable names and the sandbox. Approval is pinned to the manifest and the
program's path, hash and version; any change stops the analyzer until it is approved again.
Runs get a copy of each folder without scanner settings files a skill could ship to hide its
findings, a cleared environment, a private home and a time limit, inside bubblewrap or Landlock
(Linux), Seatbelt (macOS, best effort) or a Job Object (Windows). No sandbox stops an analyzer
from reading other files the account can read, and Windows blocks neither file reads nor network
access. API keys stay in the OS keychain and go only to the analyzer that declares them.

holdmap starts an MCP analyzer's server only for a run the user starts, pins its tool list
(including descriptions and input schemas) and asks again when it changes. Staging copies
regular files only: symlinks, junctions and `.git` are left out, and a note records how many
links were skipped. The analyzer catalog is signed with minisign and updates are
applied only after the user reviews the diff. Findings keep capped metadata, never the matched
text. The built-in Unicode check is opt-in like the other analyzers and reports path, line,
character class and count only. See [Analyzers](site/src/content/docs/analyzers.md).

## Linux GLib dependency backports

The desktop GTK3 bindings require GLib 0.18. The published 0.18.5 contains
[RUSTSEC-2024-0429](https://rustsec.org/advisories/RUSTSEC-2024-0429.html): optimized string-variant
iteration can crash. Its safe boxed-inline slice conversion also allocates only one element
before copying the whole slice, causing a heap overflow as documented in [upstream issue
#2040](https://github.com/gtk-rs/gtk-rs-core/issues/2040). holdmap uses
[verified local backports](vendor/README.md) of both upstream fixes, retaining the truthful
0.18.5 version and license. A separate local `g_malloc0` initialization fix gives `Value`
copy callbacks the zero-filled destination required by GObject; the original allocation can
crash even with one element. Linux desktop 0.3.0 and older still have the original dependency.
The CLI, TUI,
MCP server and macOS/Windows desktop do not use this Linux GTK dependency.

Cargo-deny now checks transitive unsoundness advisories explicitly. Registry scanning does not
cover local path packages; CI therefore also verifies every vendored file, both exact backports,
the local initialization change, lockfile and GTK resolution, and runs optimized Linux
regressions against the actual GLib
dependency. No GLib advisory is ignored. A clean dependency scan alone does not establish that a
local patch is safe, and the original advisory is not a false positive.

No advisory exceptions remain. Tauri updater 2.14.1 uses ZIP 9, replacing the vulnerable
Windows-only ZIP 4 dependency and allowing the three previous RustSec exceptions to be
removed. `deny.toml` also rejects ZIP versions older than 9.0.5 so GitHub's ZIP parser
advisories are enforced even before they are added to RustSec.

Analyzer secrets use the keyring 4 credential stores. Linux talks to Secret Service
through store 2 and `zbus` 6.9, because keyring 4.2 still selects the unpatched zbus 5
client. Desktop notifications keep the published Tauri plugin API through a
[verified local backport](vendor/README.md) of the same patched `zbus` release.
[RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724) is not ignored.

## Verification and limits

[CI](.github/workflows/ci.yml) runs Rust regressions on Linux and Windows, Linux desktop
builds when Rust or desktop files change, and macOS and Windows desktop builds on `main`, manual
runs and pull requests labeled `ci-full`. The macOS desktop job also runs the library tests.
It also runs desktop browser tests, cargo-deny, workflow validation and `npm audit` at all
severities for both npm lockfiles.
[Secret scanning](scripts/check-secrets.sh) checks full Git history and
current source with Gitleaks. [Architecture notes](docs/architecture.md)
describe the boundaries and fixtures behind these checks.

PNG snapshots and screen recording are local. App-view snapshots render the
visible Holdmap viewport without screen-sharing permission. Window snapshots and video capture
are limited to Holdmap's own window: macOS uses an independent-window ScreenCaptureKit filter with no
display or other-app fallback, and browsers must share the holdmap tab or window, which is verified
and refused otherwise. Capture results can contain whatever Holdmap itself shows. Exports stay local and are saved only
through an explicit user action. Native snapshot commands use the trusted-main-window gate,
opaque independent handles, private temporary files and bounded PNG validation (3840×2160,
32 MiB) before atomic saving. Cancelling a borrowed snapshot does not stop its video session.
See [capture boundaries](docs/architecture.md#png-snapshots).

These checks reduce risk; they do not prove the absence of vulnerabilities. Credential
redaction is heuristic and may miss arbitrary positional secrets. Windows privacy depends on
filesystem ACLs, including any custom state directory. Process visibility depends on OS
permissions, and macOS retains a check-to-signal race; Linux pidfds and Windows process
handles bind signalling more directly to process identity. Review plans and avoid sharing raw
history/logs without inspecting them.

Needs you also flags repo-scoped hooks, project MCP auto-approval, API endpoint overrides and
permission-bypass flags from opt-in inventory (event names and key names only), local AI
daemons or agent HTTP servers bound beyond loopback, high-risk loopback control ports such as
MCP Inspector and OpenCode, shell-wrapped MCP launches, and the same MCP name in user and
project configs. Default scans still send no probes.

Default agent scans report access from the live process table, command line and sockets without
reading agent settings. Capability inspection is explicit, through
`agents --capabilities`, the terminal Agents **c** toggle, MCP `list_agents(include_capabilities:true)`
and the desktop's **MCP & skills** workspace. Terminal inspection is scoped to the Agents
pane; turning it off or leaving the pane clears retained inventory and revokes queued file
inspection. Bounded work already underway may finish, but its result is discarded. It parses bounded supported configuration files
and lists skill file locations with optional sanitized name/purpose from a bounded YAML header.
Supported default and compatibility locations include Codex, Claude Code, Cursor, Claude Desktop, legacy Windsurf,
Gemini CLI, GitHub Copilot, Copilot CLI and Cline. Skill identity preserves its source and folder; declared
text is untrusted metadata, not an instruction. It retains no command, URL, environment/header
value or skill instruction body. Configuration can contain credentials, so parsing may read
their bytes even though those values are excluded from the result. Inventory is not a
CVE/security audit, proof of enablement, loading or use, or authorization to execute a
configured command. Custom homes, managed settings, plugins, VS Code profile MCP files and
cloud capabilities are outside this inventory's coverage. See the
[capability guide](site/src/content/docs/agents.md#mcp-and-skills).

The capability explorer changes presentation without expanding those inspection
locations. Grouped process contexts retain their original identities. Explore cards, source
comparisons and inspector tabs do not establish client acceptance, approval, activation or
execution. A missing tool catalog stays unknown; no server is launched to populate it and
no inventory-to-activity association is inferred from matching names.

## Scheduled desktop actions

Scheduling uses the trusted local main window and keeps authorization in the native process.
Creating a schedule consumes a short-lived, one-use review handle and retains the exact stop
plan or fixed local OS shutdown command. Schedules are bounded, held in memory, and dropped
when Holdmap quits. They do not accept remote hosts, arbitrary commands, force-stop options,
or protected-process overrides. Agent schedules bind the agent root's start token and product
as well as its reviewed service listeners; they do not authorize termination of the agent root.

Before dispatch, a fresh scan validates every retained stop plan, current-account process
ownership and agent ownership before any batch effect. Container schedules accept only local
Unix sockets or local named pipes; network Docker endpoints are refused. The core executor also rechecks identity and protection at each effect.
Batch execution cannot be transactional: a later OS refusal can leave earlier services stopped;
the result reports failures without retrying. Cancellation wins while a job is pending or being
checked; an atomic transition to running ends cancellation before the first effect.

A native worker checks deadlines independently of the webview and scan cadence. Missed times
beyond 60 seconds or clock divergence beyond 30 seconds require a new review. It does not
restore schedules after restart or wake a sleeping computer. Shutdown reservations prevent
competing immediate or scheduled power requests; accepted or uncertain OS outcomes retain
Power's retry latch. Tests inject clocks and executors and never request a real shutdown.
