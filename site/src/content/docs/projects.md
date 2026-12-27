---
title: Project stacks
description: Describe a project's services once in .holdmap.toml, then start and stop them in dependency order with holdmap up and down.
order: 3
---

A `.holdmap.toml` at the root of a project names its services, their ports and how to start them.
Then `holdmap up` starts them in dependency order, `holdmap status` shows them and `holdmap down`
stops them, dependents first. The same stacks appear on desktop Home and the tray, with a
reviewed Start, Stop or Restart plan.

## Write one

`holdmap init` writes a starter file from the dev servers running under the current folder.
Add `--print` to see it first. Review the generated commands before starting them; captured
credentials are redacted and must be supplied separately, such as through environment variables.
On Windows, generated commands use Windows PowerShell to preserve literal process arguments.
Commands that cannot be reconstructed safely are left for manual review. Commands you write
yourself use `cmd.exe` syntax on Windows and `sh` syntax on Unix. A typical file:

```toml
name = "shop"            # optional; defaults to the folder name
protect = [5432]         # ports protected from CLI stop actions

[services.api]
port = 4000
command = "npm run dev"  # run through your shell, with PORT set
cwd = "apps/api"         # relative to this file
health = "/health"       # HTTP path checked by `status` (optional)

[services.web]
port = 3000
command = "npm run dev"
cwd = "apps/web"
depends_on = ["api"]     # started after api accepts connections
env = { API_URL = "http://localhost:4000" }

[services.db]
port = 5432              # no command: started elsewhere (docker compose), only checked
```

| Key | Meaning |
|---|---|
| `port` | The TCP port the service listens on. |
| `command` | How to start it. Runs through your shell with `PORT` set. Leave it out for services something else starts. |
| `cwd` | Working directory, relative to the file. |
| `depends_on` | Services that must be accepting connections first. |
| `env` | Extra environment variables. |
| `health` | HTTP path `status` probes. |
| `ready_timeout_s` | How long `up` waits for the port. |

## Run it

```sh
holdmap up        # dependencies first; waits until each port accepts connections
holdmap status    # running, stopped or held by something else, with HTTP status
holdmap down      # dependents first, through the usual safety checks
```

```text
→ shop ~/code/shop/.holdmap.toml
  ✔ db :5432 already running (PostgreSQL · container shop-db-1)
  ✔ api :4000 up after 0.8 s PID 51210 · log ~/.config/holdmap/logs/shop-api.log
  ✔ web :3000 up after 1.4 s PID 51244 · log ~/.config/holdmap/logs/shop-web.log
✔ shop is up
```

If a port is held by something that isn't part of the stack, `up` stops and tells you who it is.
`holdmap up --replace` stops it first (with the normal plan and confirmation); ports listed in
`protect` are left running. `down` leaves services without a `command` (such as a database
container) alone unless you pass `--all`, and `--dry-run` shows what `up` or `down` would do.

## Safety

The CLI and terminal UI read `protect` from the nearest project file above the current folder.
Protection applies to every listener affected by a stop, including PID, name, cluster and
process-tree targets, replacement and restart. An invalid or untrusted project file blocks
these actions. `up` and `down` also honor the project file selected with `--file`.
Only an explicit `holdmap stop --allow-protected` (or `kill --allow-protected`) overrides the
project setting. The desktop app and MCP server use the shared process protection rules;
they do not load this CLI project setting.

The file runs commands through your shell. On Unix, holdmap requires a file owned by you (or
root) that is not group- or world-writable; a file from another account in a shared folder such
as `/tmp` is refused. These checks apply to the file, not its parent directory. Windows relies
on the checkout's ACLs, so use a project folder that other accounts cannot modify.
