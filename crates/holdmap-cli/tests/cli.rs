//! End-to-end tests for the `holdmap` binary.

use assert_cmd::Command;
use predicates::prelude::*;
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// The binary with colour off, no Docker and a throwaway state directory, so tests that stop
/// processes never write to the developer's real history. Tests that check state pass their own
/// `HOLDMAP_HOME` (the later `env` wins).
fn hm() -> Command {
    static HOME: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let home = HOME.get_or_init(home);
    let mut c = Command::cargo_bin("holdmap").unwrap();
    c.env("HOLDMAP_COLOR", "never")
        .env("HOLDMAP_HOME", home.path())
        .arg("--no-docker");
    c
}

fn free_port() -> u16 {
    // bind(:0) then drop lets parallel ephemeral listeners or outbound connections
    // immediately reuse the port before the CLI checks it. Choose distinct candidates
    // below the default Linux/macOS/Windows ephemeral ranges and probe every address.
    // This is a free-port observation, not a reservation against unrelated processes.
    static NEXT: AtomicUsize = AtomicUsize::new(12_000);
    loop {
        let candidate = NEXT.fetch_add(1, Ordering::Relaxed);
        assert!(
            candidate < 16_000,
            "no unused fixture TCP port found in 12000..16000"
        );
        let port = candidate as u16;
        if holdmap_core::probe_tcp(port) == holdmap_core::ProbeResult::Free {
            return port;
        }
    }
}

#[test]
fn help_mentions_examples_and_exit_codes() {
    hm().arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("EXAMPLES"))
        .stdout(predicate::str::contains("EXIT CODES"));
}

#[test]
fn list_json_is_valid_and_contains_our_listener() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let out = hm().args(["list", "--json"]).output().unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let entries = v["entries"].as_array().unwrap();
    let ours = entries
        .iter()
        .find(|e| e["port"] == port)
        .expect("our listener is listed");
    assert_eq!(ours["protocol"], "tcp");
    assert_eq!(ours["pid"], std::process::id());
}

#[test]
fn list_plain_table_has_header() {
    let _l = TcpListener::bind("127.0.0.1:0").unwrap();
    hm().args(["list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("PORT"));
}

#[test]
fn explain_free_port_succeeds() {
    let port = free_port();
    hm().args(["explain", &port.to_string()])
        .assert()
        .success()
        .stdout(predicate::str::contains("is free"));
}

#[test]
fn a_lone_port_number_explains_that_port() {
    let port = free_port();
    // Not `hm()`: it puts `--no-docker` first, and the shorthand is exactly `holdmap <port>`.
    Command::cargo_bin("holdmap")
        .unwrap()
        .env("HOLDMAP_COLOR", "never")
        .env("HOLDMAP_HOME", home().path())
        .arg(port.to_string())
        .assert()
        .success()
        .stdout(predicate::str::contains(format!("Port {port} is free")));
}

#[test]
fn explain_busy_port_names_the_owner() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let out = hm()
        .args(["explain", &port.to_string(), "--json"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["status"], "busy");
    assert!(v["headline"]
        .as_str()
        .unwrap()
        .contains(&std::process::id().to_string()));
}

#[test]
fn stop_refuses_to_kill_itself_or_its_parent() {
    // The listener belongs to the test process, which is holdmap's parent: must be blocked.
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    hm().args(["stop", &port.to_string(), "--yes"])
        .assert()
        .code(3);
    // …and we're still alive with the socket open.
    assert!(l.local_addr().is_ok());
}

#[test]
fn stop_dry_run_on_free_port_reports_nothing_to_do() {
    let port = free_port();
    hm().args(["stop", &port.to_string(), "--dry-run"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("free").or(predicate::str::contains("Nothing")));
}

#[test]
fn free_port_returns_bindable_ports() {
    // The CLI answers "free right now". An unrelated process (a parallel test, an outbound
    // connection) can take one of the ports between that answer and our bind, so the check is
    // allowed three fresh answers; a CLI that returns busy ports fails all three.
    let mut last = String::new();
    for _ in 0..3 {
        let out = hm()
            .args(["free-port", "--count", "3", "--json"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let ports = v["ports"].as_array().unwrap();
        assert_eq!(ports.len(), 3);
        let held: Result<Vec<_>, _> = ports
            .iter()
            .map(|p| TcpListener::bind(("127.0.0.1", p.as_u64().unwrap() as u16)))
            .collect();
        match held {
            Ok(_) => return,
            Err(e) => last = e.to_string(),
        }
    }
    panic!("free-port returned a busy port three times in a row: {last}");
}

#[test]
fn free_port_near_skips_busy() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let out = hm()
        .args(["free-port", "--near", &port.to_string()])
        .output()
        .unwrap();
    let got: u16 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
    assert!(got > port);
}

#[test]
fn wait_times_out_with_exit_1() {
    let port = free_port();
    hm().args(["wait", &port.to_string(), "--timeout", "300ms", "--quiet"])
        .timeout(Duration::from_secs(10))
        .assert()
        .code(1);
}

#[test]
fn wait_succeeds_when_listening() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    hm().args(["wait", &port.to_string(), "--timeout", "3s"])
        .assert()
        .success();
}

#[test]
fn wait_free_succeeds_on_free_port() {
    let port = free_port();
    hm().args(["wait", &port.to_string(), "--free", "--timeout", "1s", "-q"])
        .assert()
        .success();
}

#[test]
fn wait_free_times_out_while_our_listener_is_held() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    hm().args([
        "wait",
        &port.to_string(),
        "--free",
        "--timeout",
        "300ms",
        "-q",
    ])
    .timeout(Duration::from_secs(10))
    .assert()
    .code(1);
    assert!(listener.local_addr().is_ok());
}

#[test]
fn bad_target_is_a_usage_error() {
    hm().args(["explain", "not-a-port"]).assert().failure();
}

#[test]
fn stop_and_kill_reject_out_of_range_ports() {
    for (cmd, port) in [("stop", "0"), ("stop", "99999"), ("kill", ":0")] {
        hm().args([cmd, port, "--dry-run"])
            .assert()
            .code(2)
            .stderr(predicate::str::contains("not a valid port (1–65535)"));
    }
}

#[test]
fn tui_without_a_terminal_is_a_clean_error_not_a_panic() {
    hm().arg("tui")
        .write_stdin("")
        .timeout(Duration::from_secs(10))
        .assert()
        .code(2)
        .stderr(predicate::str::contains("needs an interactive terminal"))
        .stderr(predicate::str::contains("panicked").not());
}

#[test]
fn completions_and_man_render() {
    hm().args(["completions", "zsh"])
        .assert()
        .success()
        .stdout(predicate::str::contains("holdmap"));
    hm().arg("man")
        .assert()
        .success()
        .stdout(predicate::str::contains(".TH"));
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::process::{Child, Stdio};

    fn python_listener(port: u16, ignore_term: bool) -> Option<Child> {
        let code = format!(
            "import socket,signal,time\n{}s=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)\ns.bind(('127.0.0.1',{port}));s.listen()\ntime.sleep(60)",
            if ignore_term { "signal.signal(signal.SIGTERM, signal.SIG_IGN)\n" } else { "" }
        );
        let child = std::process::Command::new("python3")
            .args(["-c", &code])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        for _ in 0..50 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return Some(child);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        None
    }

    #[test]
    fn stop_frees_a_real_listener() {
        let port = free_port();
        let Some(mut child) = python_listener(port, false) else {
            eprintln!("python3 not available; skipping");
            return;
        };
        hm().args(["stop", &port.to_string(), "--yes"])
            .timeout(Duration::from_secs(20))
            .assert()
            .success()
            .stdout(predicate::str::contains("free"));
        let _ = child.wait();
        TcpListener::bind(("127.0.0.1", port)).expect("port was freed");
    }

    #[test]
    fn stop_escalates_to_sigkill_when_sigterm_is_ignored() {
        let port = free_port();
        let Some(mut child) = python_listener(port, true) else {
            return;
        };
        hm().args([
            "stop",
            &port.to_string(),
            "--yes",
            "--timeout",
            "500ms",
            "--json",
        ])
        .timeout(Duration::from_secs(20))
        .assert()
        .success()
        .stdout(predicate::str::contains("SIGKILL"));
        let _ = child.wait();
    }

    /// Stops whatever is left on a port when a stack test ends, even if it failed half-way.
    struct Cleanup(u16, std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = hm()
                .env("HOLDMAP_HOME", &self.1)
                .args(["stop", &self.0.to_string(), "--yes", "--force"])
                .timeout(Duration::from_secs(10))
                .output();
        }
    }

    #[test]
    fn project_stack_up_status_down() {
        let port = free_port();
        let dir = home();
        let state = home();
        std::fs::write(
            dir.path().join(".holdmap.toml"),
            format!(
                "name = \"e2e\"\n\n[services.web]\nport = {port}\ncommand = \"exec python3 -m http.server $PORT --bind 127.0.0.1\"\nhealth = \"/\"\nready_timeout_s = 20\n"
            ),
        )
        .unwrap();
        let _guard = Cleanup(port, state.path().to_path_buf());
        let file = dir.path().to_str().unwrap();
        let run = |args: &[&str]| {
            let out = hm()
                .env("HOLDMAP_HOME", state.path())
                .current_dir(dir.path())
                .args(args)
                .timeout(Duration::from_secs(30))
                .output()
                .unwrap();
            (
                out.status.code(),
                String::from_utf8_lossy(&out.stdout).to_string(),
                String::from_utf8_lossy(&out.stderr).to_string(),
            )
        };
        if std::process::Command::new("python3")
            .arg("-V")
            .output()
            .is_err()
        {
            return;
        }

        let (code, out, err) = run(&["up", "--file", file]);
        assert_eq!(code, Some(0), "up failed: {out}{err}");
        assert!(out.contains("web") && out.contains("up after"), "{out}");

        // Already running: nothing to do, still success.
        let (code, out, _) = run(&["up"]);
        assert_eq!(code, Some(0));
        assert!(out.contains("already running"), "{out}");

        let (code, out, err) = run(&["status", "--json"]);
        assert_eq!(code, Some(0), "{out}{err}");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let web = &v["services"][0];
        assert_eq!(web["name"], "web");
        assert_eq!(web["port"], port);
        assert_eq!(web["state"], "running");
        assert_eq!(web["http"]["status"], 200);

        let (code, out, _) = run(&["down", "--dry-run"]);
        assert_eq!(code, Some(0));
        assert!(out.contains(&format!(":{port}")), "{out}");
        assert!(
            std::net::TcpStream::connect(("127.0.0.1", port)).is_ok(),
            "dry run stopped it"
        );

        let (code, out, err) = run(&["down", "--yes"]);
        assert_eq!(code, Some(0), "down failed: {out}{err}");
        let mut released_port = None;
        for _ in 0..50 {
            if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
                released_port = Some(listener);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // Keep the successful bind: dropping it and binding again lets a parallel test
        // select this newly free ephemeral port between the two binds.
        assert!(
            released_port.is_some(),
            "down did not free the port within 5s"
        );
        drop(released_port);

        let (code, _, _) = run(&["status", "--no-http"]);
        assert_eq!(code, Some(1), "status is non-zero when a service is down");
    }

    #[test]
    fn up_skips_only_the_dependents_of_a_service_that_fails() {
        let (db, api, docs) = (free_port(), free_port(), free_port());
        let dir = home();
        std::fs::write(
            dir.path().join(".holdmap.toml"),
            format!(
                "[services.db]\nport = {db}\n\n[services.api]\nport = {api}\ncommand = \"true\"\ndepends_on = [\"db\"]\n\n[services.docs]\nport = {docs}\ncommand = \"true\"\n"
            ),
        )
        .unwrap();
        hm().env("HOLDMAP_HOME", dir.path())
            .current_dir(dir.path())
            .args(["up", "--dry-run"])
            .timeout(Duration::from_secs(20))
            .assert()
            .code(1)
            .stderr(predicate::str::contains("db"))
            .stderr(predicate::str::contains("skipped: it depends on db"))
            .stdout(predicate::str::contains("docs"))
            .stdout(predicate::str::contains("would run"));
    }

    #[test]
    fn up_refuses_a_port_held_by_something_else() {
        let port = free_port();
        let Some(mut child) = python_listener(port, false) else {
            return;
        };
        let dir = home();
        std::fs::write(
            dir.path().join(".holdmap.toml"),
            format!("[services.api]\nport = {port}\ncommand = \"true\"\n"),
        )
        .unwrap();
        hm().env("HOLDMAP_HOME", dir.path())
            .current_dir(dir.path())
            .args(["up"])
            .timeout(Duration::from_secs(20))
            .assert()
            .code(1)
            .stderr(predicate::str::contains("--replace"));
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn stop_all_dev_dry_run_lists_a_dev_server() {
        let port = free_port();
        let mut child = std::process::Command::new("python3")
            .args([
                "-m",
                "http.server",
                &port.to_string(),
                "--bind",
                "127.0.0.1",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        for _ in 0..50 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let out = hm()
            .args(["stop", "--all-dev", "--dry-run", "--json"])
            .timeout(Duration::from_secs(20))
            .output()
            .unwrap();
        let _ = child.kill();
        let _ = child.wait();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains(&format!(":{port}")), "{text}");
    }

    #[test]
    fn run_frees_port_then_execs_with_port_env() {
        let port = free_port();
        let Some(mut child) = python_listener(port, false) else {
            return;
        };
        hm().args([
            "run",
            "-p",
            &port.to_string(),
            "--yes",
            "--",
            "sh",
            "-c",
            "echo got=$PORT",
        ])
        .timeout(Duration::from_secs(20))
        .assert()
        .success()
        .stdout(predicate::str::contains(format!("got={port}")));
        let _ = child.wait();
    }
}

fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    holdmap_core::util::create_private_dir(home.path()).unwrap();
    home
}

#[test]
fn graph_exports_json_dot_and_mermaid() {
    let out = hm().args(["graph", "--all", "--json"]).output().unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["nodes"].is_array() && v["edges"].is_array() && v["clusters"].is_array());
    hm().args(["graph", "--all", "--dot"])
        .assert()
        .success()
        .stdout(predicate::str::starts_with("digraph holdmap {"));
    hm().args(["mesh", "--all", "--format", "mermaid"])
        .assert()
        .success()
        .stdout(predicate::str::starts_with("flowchart LR"));
    hm().args(["graph", "--cluster", "definitely-not-a-cluster"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no cluster named"));
}

#[test]
fn graph_shows_a_live_connection_between_two_processes() {
    if std::process::Command::new("python3")
        .arg("-V")
        .output()
        .is_err()
    {
        return;
    }
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let mut client = std::process::Command::new("python3")
        .args([
            "-c",
            &format!("import socket,time; s=socket.create_connection(('127.0.0.1',{port})); print('ok', flush=True); time.sleep(30)"),
        ])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let (_conn, _) = l.accept().unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(client.stdout.as_mut().unwrap()),
        &mut line,
    )
    .unwrap();
    let out = hm().args(["graph", "--all", "--json"]).output().unwrap();
    let _ = client.kill();
    let _ = client.wait();
    let g: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let client_id = format!("svc:{}", client.id());
    let edge = g["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["from"] == client_id.as_str() && e["port"] == port)
        .unwrap_or_else(|| panic!("no edge from {client_id} to :{port}: {}", g["edges"]));
    assert_eq!(edge["kind"], "local");
}

#[test]
fn pins_round_trip_in_an_isolated_home() {
    let h = home();
    hm().env("HOLDMAP_HOME", h.path())
        .args(["pin", "3999", "--label", "demo"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Pinned :3999"));
    let out = hm()
        .env("HOLDMAP_HOME", h.path())
        .args(["pins", "--json"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v[0]["port"], 3999);
    assert_eq!(v[0]["label"], "demo");
    hm().env("HOLDMAP_HOME", h.path())
        .args(["pin", "3999"])
        .assert()
        .success()
        .stdout(predicate::str::contains(":3999 is already pinned"));
    hm().env("HOLDMAP_HOME", h.path())
        .args(["unpin", "3999"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Unpinned :3999"));
    hm().env("HOLDMAP_HOME", h.path())
        .args(["unpin", "3999"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains(":3999 isn't pinned"));
    hm().env("HOLDMAP_HOME", h.path())
        .args(["pins", "--json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("[]"));
}

#[test]
fn history_restart_and_open() {
    let h = home();
    hm().env("HOLDMAP_HOME", h.path())
        .args(["history", "--json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("[]"));
    let port = free_port();
    hm().env("HOLDMAP_HOME", h.path())
        .args(["restart", &port.to_string()])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no record"));
    hm().args(["open", "--print", "3000"])
        .assert()
        .success()
        .stdout("http://localhost:3000\n");
}

#[test]
fn stop_unknown_cluster_is_nothing_to_stop() {
    hm().args(["stop", "--cluster", "nope", "--dry-run"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("No cluster named"));
}

#[cfg(target_os = "linux")]
#[test]
fn ssh_agentless_local_lists_ports() {
    if std::process::Command::new("ss").arg("-V").output().is_err() {
        return;
    }
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let out = hm()
        .args(["ssh", "local", "list", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["platform"], "remote:local");
    assert!(v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["port"] == port));
}

#[test]
fn watch_runs_for_a_bounded_number_of_polls() {
    hm().args(["watch", "--json", "--polls", "2", "--interval", "50ms"])
        .assert()
        .success();
}

#[test]
fn hint_explains_a_busy_port_and_stays_quiet_otherwise() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    hm().args([
        "hint",
        "--exit-code",
        "1",
        "--",
        &format!("npm run dev -- --port {port}"),
    ])
    .assert()
    .success()
    .stderr(predicate::str::contains(format!("holdmap stop {port}")));
    // A client command, or a server whose port is free, prints nothing.
    hm().args([
        "hint",
        "--exit-code",
        "1",
        "--",
        &format!("curl localhost:{port}"),
    ])
    .assert()
    .success()
    .stderr(predicate::str::is_empty());
    let free = free_port();
    hm().args([
        "hint",
        "--exit-code",
        "1",
        "--",
        &format!("vite --port {free}"),
    ])
    .assert()
    .success()
    .stderr(predicate::str::is_empty());
}

#[test]
fn init_prints_shell_hooks() {
    for (shell, needle) in [
        ("zsh", "add-zsh-hook"),
        ("bash", "PROMPT_COMMAND"),
        ("fish", "fish_postexec"),
        ("pwsh", "LASTEXITCODE"),
    ] {
        hm().args(["init", shell])
            .assert()
            .success()
            .stdout(predicate::str::contains(needle))
            .stdout(predicate::str::contains("holdmap hint"));
    }
}

#[test]
fn project_file_errors_are_reported_with_the_path() {
    let dir = home();
    std::fs::write(
        dir.path().join(".holdmap.toml"),
        "[services.web]\nport = 3000\nhealth = \"nope\"\n",
    )
    .unwrap();
    hm().current_dir(dir.path())
        .env("HOLDMAP_HOME", dir.path())
        .args(["status"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(".holdmap.toml"));
}

#[test]
fn a_missing_project_file_is_one_clear_error() {
    let out = hm()
        .args(["up", "--file", "/nonexistent/holdmap-test.toml"])
        .assert()
        .code(2)
        .get_output()
        .stderr
        .clone();
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.contains("can't read /nonexistent/holdmap-test.toml"),
        "{text}"
    );
    // The cause is already in the message, so it isn't repeated as "caused by".
    assert!(!text.contains("caused by"), "{text}");
}

#[test]
fn bad_input_and_broken_state_never_panic() {
    let dir = home();
    // A plain file where holdmap's state folder should be.
    let blocked = dir.path().join("state-is-a-file");
    std::fs::write(&blocked, b"x").unwrap();
    std::fs::write(dir.path().join(".holdmap.toml"), "not = [toml").unwrap();
    let cases: &[&[&str]] = &[
        &["--bogus"],
        &["nosuch"],
        &["wait", "1", "--timeout", "1"],
        &["agents", "999999"],
        &["pins"],
        &["history"],
        &["status"],
        &["list", "--json"],
    ];
    for args in cases {
        let out = hm()
            .current_dir(dir.path())
            .env("HOLDMAP_HOME", &blocked)
            .env_remove("HOME")
            .env("RUST_BACKTRACE", "1")
            .args(*args)
            .timeout(Duration::from_secs(30))
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stderr.contains("panicked") && !stderr.contains("stack backtrace"),
            "{args:?}: {stderr}"
        );
        assert!(
            matches!(out.status.code(), Some(0..=4)),
            "{args:?}: {:?}",
            out.status
        );
    }
}

#[test]
fn init_project_writes_a_valid_file() {
    let dir = home();
    hm().current_dir(dir.path())
        .env("HOLDMAP_HOME", dir.path())
        .args(["init"])
        .assert()
        .success();
    let text = std::fs::read_to_string(dir.path().join(".holdmap.toml")).unwrap();
    assert!(text.contains("name ="), "{text}");
    // A second run refuses to overwrite.
    hm().current_dir(dir.path())
        .env("HOLDMAP_HOME", dir.path())
        .args(["init"])
        .assert()
        .failure();
}

#[test]
fn needs_json_is_a_list_of_items() {
    let out = hm().args(["needs", "--json"]).output().unwrap();
    assert!(out.status.success());
    let items: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    for item in items.as_array().expect("a JSON array") {
        for key in ["id", "rule", "severity", "title", "detail", "target"] {
            assert!(item.get(key).is_some(), "{key} missing");
        }
    }
}

#[test]
fn needs_text_runs_read_only() {
    hm().arg("needs").assert().success();
}

#[test]
fn analyzer_keys_must_be_declared_by_the_manifest() {
    hm().args([
        "analyzers",
        "key",
        "set",
        "nvidia.skillspector",
        "NVIDIA_API_KEY",
    ])
    .write_stdin("nvapi-should-not-be-stored\n")
    .assert()
    .failure()
    .stderr(predicate::str::contains("doesn't declare a key"));
}

#[test]
fn automatic_runs_need_an_approved_analyzer() {
    hm().args(["analyzers", "auto", "nvidia.skillspector", "on"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Turn it on first"));
}

#[test]
fn the_signed_catalog_is_reported_and_bad_imports_are_refused() {
    hm().args(["analyzers", "catalog"])
        .assert()
        .success()
        .stdout(predicate::str::contains("built into holdmap"));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("analyzers.json");
    std::fs::write(&file, "{}").unwrap();
    std::fs::write(dir.path().join("analyzers.json.minisig"), "not a signature").unwrap();
    hm().args(["analyzers", "catalog", "import"])
        .arg(&file)
        .assert()
        .failure()
        .stderr(predicate::str::contains("signature is not valid"));
    hm().args(["analyzers", "catalog", "accept"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no catalog update is waiting"));
}

#[test]
fn registering_an_analyzer_validates_the_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.toml");
    std::fs::write(&file, "schema = 1\nid = \"x\"\n").unwrap();
    hm().args(["analyzers", "add"])
        .arg(&file)
        .assert()
        .failure()
        .stderr(predicate::str::contains("manifest"));
    hm().args(["analyzers", "remove", "nvidia.skillspector"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("catalog"));
}

/// The released CLI reaches MCP analyzers added by URL: a closed loopback port gives a
/// connection error, not "this build can't reach MCP servers over HTTP".
#[cfg(feature = "mcp-runner")]
#[test]
fn analyzers_added_by_url_are_reachable_over_http() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("http://127.0.0.1:{}/mcp", free_port());
    hm().env("HOLDMAP_HOME", dir.path())
        .args([
            "analyzers",
            "add",
            "--mcp",
            "--id",
            "local.http",
            "--name",
            "HTTP",
            "--url",
            &url,
        ])
        .assert()
        .success();
    let out = hm()
        .env("HOLDMAP_HOME", dir.path())
        .args(["analyzers", "tools", "local.http", "--yes"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let text =
        String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    assert!(
        !text.contains("can't reach MCP servers over HTTP"),
        "{text}"
    );
}

/// Adding a preset registers it off; re-adding the exact manifest after approval keeps the
/// approval and says so instead of claiming it is off.
#[cfg(unix)]
#[test]
fn re_adding_an_approved_manifest_keeps_it_approved_and_the_list_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("store");
    hm().env("HOLDMAP_HOME", &store)
        .args(["analyzers", "add", "--preset", "pycqa.bandit"])
        .assert()
        .success()
        .stdout(predicate::str::contains("It is off"));
    let file = dir.path().join("t.toml");
    std::fs::write(
        &file,
        "schema = 1\nid = \"local.true\"\nname = \"True\"\npublisher = \"me\"\n\
         homepage = \"https://example.com\"\nlicense = \"MIT\"\nsummary = \"Does nothing.\"\n\
         [runner]\nkind = \"cli\"\ncommand = \"true\"\nargs = [\"{subject.dir}\"]\nper_subject = \"skill\"\n\
         [permissions]\nread = [\"{subject.dir}\"]\n[output]\nformat = \"sarif\"\n",
    )
    .unwrap();
    let add = || {
        hm().env("HOLDMAP_HOME", &store)
            .args(["analyzers", "add"])
            .arg(&file)
            .assert()
            .success()
    };
    add().stdout(predicate::str::contains("It is off"));
    hm().env("HOLDMAP_HOME", &store)
        .args(["analyzers", "approve", "local.true", "--yes"])
        .assert()
        .success();
    add().stdout(predicate::str::contains("already registered and approved"));
    hm().env("HOLDMAP_HOME", &store)
        .args(["analyzers", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Analyzers are off until you approve one").not())
        .stdout(predicate::str::contains(
            "Each analyzer stays off until you approve it",
        ));
}

/// Skill trust, risks and the schedule work on an empty store, read nothing they don't need,
/// and the table formats and snooze limits hold.
#[test]
fn trust_risks_schedule_and_table_formats_on_an_empty_store() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("store");
    let run = |args: &[&str]| {
        let mut c = hm();
        c.env("HOLDMAP_HOME", &store)
            .env("HOME", dir.path())
            .args(args);
        c.assert()
    };
    run(&["analyzers", "skills", "--no-scan"])
        .success()
        .stdout(predicate::str::contains("No skills found."));
    run(&["analyzers", "skills", "--no-scan", "--format", "csv"])
        .success()
        .stdout(predicate::str::starts_with(
            "skill,state,agents,folder,files,bytes,sha256",
        ));
    run(&["analyzers", "trust", "skill:nope", "--reason", "checked"]).failure();
    run(&["analyzers", "risks", "--format", "markdown"])
        .success()
        .stdout(predicate::str::starts_with("| scope | key | band | points"));
    run(&["analyzers", "risks"])
        .success()
        .stdout(predicate::str::contains("No risks"));
    run(&["analyzers", "schedule"])
        .success()
        .stdout(predicate::str::contains("Scheduled scans  off"))
        .stdout(predicate::str::contains("Settings → Analyzers"));
    run(&["analyzers", "schedule", "--json"])
        .success()
        .stdout(predicate::str::contains("\"enabled\": false"));
    run(&["insights", "--format", "csv"])
        .success()
        .stdout(predicate::str::starts_with(
            "analyzer,severity,state,new,rule,title",
        ))
        .stdout(predicate::str::contains("snoozed_until,reason"));
    run(&["insights", "--format", "markdown"])
        .success()
        .stdout(predicate::str::starts_with("| analyzer | severity |"));
    run(&["insights", "snooze", "abc", "--days", "91"]).failure();
    run(&["insights", "snooze", "abc", "--until", "someday"])
        .failure()
        .stderr(predicate::str::contains("is not a date"));
    run(&["insights", "snooze", "abc", "--until", "2020-01-01"])
        .failure()
        .stderr(predicate::str::contains("90 days ahead"));
}

#[test]
fn analyzers_run_nothing_to_check_is_a_clean_note() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("store");
    let mut approve = hm();
    approve
        .env("HOLDMAP_HOME", &store)
        .env("HOME", dir.path())
        .args(["analyzers", "approve", "holdmap.osv", "--yes"]);
    approve.assert().success();

    let out = hm()
        .env("HOLDMAP_HOME", &store)
        .env("HOME", dir.path())
        .args(["analyzers", "run", "holdmap.osv"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("No pinned packages to check"), "{stdout}");
    assert!(!stdout.to_lowercase().contains("failed"), "{stdout}");

    let json = hm()
        .env("HOLDMAP_HOME", &store)
        .env("HOME", dir.path())
        .args(["analyzers", "--json", "run", "holdmap.osv"])
        .output()
        .unwrap();
    assert!(json.status.success());
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["status"], "complete");
    assert_eq!(value["subjects"].as_array().map(Vec::len), Some(0));
    let notes = value["notes"].as_array().cloned().unwrap_or_default();
    assert!(notes.iter().any(|n| n
        .as_str()
        .is_some_and(|s| s.contains("No pinned packages to check"))));

    hm().env("HOLDMAP_HOME", dir.path().join("empty"))
        .env("HOME", dir.path())
        .args(["analyzers", "run", "holdmap.osv"])
        .assert()
        .failure();
}
