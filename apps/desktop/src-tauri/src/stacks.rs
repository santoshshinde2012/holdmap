//! Project stacks from `.holdmap.toml`: discovery, status, and reviewed start/stop/restart.
//! Commands stay behind the same trust check as the CLI. Nothing starts until the user
//! confirms the reviewed plan.

use crate::state::{scan_now, AppState};
use holdmap_core::stack::{self, Service, ServiceState, Stack};
use holdmap_core::{execute, StopOptions, Target};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use tauri::{AppHandle, Manager, State};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StackServiceView {
    pub name: String,
    pub port: Option<u16>,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StackView {
    pub name: String,
    pub root: String,
    pub file: String,
    pub trusted: bool,
    /// Why the file is not trusted, when it isn't. The path is in `file`.
    pub trust_reason: Option<String>,
    pub services: Vec<StackServiceView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StackPlan {
    pub name: String,
    pub action: String,
    pub lines: Vec<String>,
}

fn state_label(state: ServiceState) -> &'static str {
    match state {
        ServiceState::Running => "running",
        ServiceState::Stopped => "stopped",
        ServiceState::Conflict => "conflict",
        ServiceState::Unknown => "unknown",
    }
}

fn view(
    stack: &Stack,
    snap: &holdmap_core::Snapshot,
    trusted: bool,
    trust_reason: Option<String>,
) -> StackView {
    StackView {
        name: stack.name.clone(),
        root: stack.root.display().to_string(),
        file: stack.file.display().to_string(),
        trusted,
        trust_reason,
        services: stack
            .status(snap)
            .into_iter()
            .map(|s| StackServiceView {
                name: s.name,
                port: s.port,
                state: state_label(s.state).into(),
            })
            .collect(),
    }
}

fn discover_roots(report: &holdmap_core::agents::AgentsReport) -> Vec<PathBuf> {
    let mut roots = BTreeSet::new();
    for agent in &report.agents {
        for folder in &agent.folders {
            roots.insert(folder.path.clone());
        }
    }
    for agent in &report.configured {
        if let Some(folder) = agent
            .capabilities
            .locations
            .iter()
            .map(|p| p.path.as_str())
            .find(|p| !p.is_empty())
        {
            roots.insert(PathBuf::from(folder));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.insert(cwd);
    }
    roots.into_iter().collect()
}

fn load_stack(path: &Path) -> Result<(Stack, bool, Option<String>), String> {
    let trust = stack::check_trusted(path);
    let trusted = trust.is_ok();
    let reason = trust.err().map(|e| e.to_string());
    let stack = stack::load(path).map_err(|e| e.to_string())?;
    Ok((stack, trusted, reason))
}

/// Stacks found from running agents' project folders.
pub(crate) fn list_stacks(state: &AppState) -> Result<Vec<StackView>, String> {
    let snap = state
        .snapshot(false, Duration::from_millis(1000))
        .map_err(|e| e.to_string())?;
    let report = state
        .with_engine(Duration::ZERO, holdmap_core::Engine::agents)
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for root in discover_roots(&report) {
        let Some(file) = stack::find(&root) else {
            continue;
        };
        if !seen.insert(file.clone()) {
            continue;
        }
        match load_stack(&file) {
            Ok((stack, trusted, reason)) => out.push(view(&stack, &snap, trusted, reason)),
            Err(error) => out.push(StackView {
                name: file
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("stack")
                    .into(),
                root: file
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                file: file.display().to_string(),
                trusted: false,
                trust_reason: Some(error),
                services: Vec::new(),
            }),
        }
    }
    Ok(out)
}

/// Stacks found from running agents' project folders.
#[tauri::command]
pub fn stacks(state: State<AppState>) -> Result<Vec<StackView>, String> {
    list_stacks(&state)
}

/// A reviewed start, stop or restart plan. Nothing is executed here.
#[tauri::command]
pub fn stack_plan(file: String, action: String) -> Result<StackPlan, String> {
    let path = PathBuf::from(&file);
    stack::check_trusted(&path).map_err(|e| e.to_string())?;
    let stack = stack::load(&path).map_err(|e| e.to_string())?;
    let lines = match action.as_str() {
        "start" => stack
            .start_order(&[])
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|s| match &s.command {
                Some(cmd) => format!("Start {} · {}", s.name, cmd),
                None => format!("{} has no command; holdmap only checks its port", s.name),
            })
            .collect(),
        "stop" => stack
            .stop_order(&[])
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|s| format!("Stop {} on :{}", s.name, s.port.unwrap_or(0)))
            .collect(),
        "restart" => {
            let mut lines: Vec<String> = stack
                .stop_order(&[])
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|s| format!("Stop {} on :{}", s.name, s.port.unwrap_or(0)))
                .collect();
            lines.extend(
                stack
                    .start_order(&[])
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .filter_map(|s| {
                        s.command
                            .as_ref()
                            .map(|cmd| format!("Start {} · {}", s.name, cmd))
                    }),
            );
            lines
        }
        _ => return Err("Choose start, stop or restart.".into()),
    };
    Ok(StackPlan {
        name: stack.name,
        action,
        lines,
    })
}

/// Run a reviewed start, stop or restart. Trust is checked again; nothing runs from an
/// untrusted file. Stops go through the same engine plans as the rest of the app.
#[tauri::command]
pub fn stack_run(app: AppHandle, file: String, action: String) -> Result<StackPlan, String> {
    let path = PathBuf::from(&file);
    stack::check_trusted(&path).map_err(|e| e.to_string())?;
    let stack = stack::load(&path).map_err(|e| e.to_string())?;
    let state = app.state::<AppState>();
    let lines = match action.as_str() {
        "stop" => stop_services(&state, &stack)?,
        "start" => start_services(&state, &stack)?,
        "restart" => {
            let mut lines = stop_services(&state, &stack)?;
            lines.extend(start_services(&state, &stack)?);
            lines
        }
        _ => return Err("Choose start, stop or restart.".into()),
    };
    Ok(StackPlan {
        name: stack.name,
        action,
        lines,
    })
}

fn stop_services(state: &AppState, stack: &Stack) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    for service in stack.stop_order(&[]).map_err(|e| e.to_string())? {
        let Some(port) = service.port else {
            continue;
        };
        if stack.protect.contains(&port) {
            lines.push(format!(
                "{} on :{port} is protected; left running",
                service.name
            ));
            continue;
        }
        let engine = scan_now(false, state.docker())?;
        let status = stack
            .status(engine.snapshot())
            .into_iter()
            .find(|s| s.name == service.name);
        match status.as_ref().map(|s| s.state) {
            Some(ServiceState::Running) => {
                let plan = engine.plan(&Target::Port(port), &StopOptions::default());
                if plan.is_blocked() {
                    lines.push(format!("{} on :{port} was not stopped", service.name));
                    continue;
                }
                let report = execute(&plan, &mut |_| {});
                lines.push(if report.success {
                    format!("Stopped {} on :{port}", service.name)
                } else {
                    format!("Couldn't stop {} on :{port}", service.name)
                });
            }
            Some(ServiceState::Conflict) => {
                lines.push(format!(
                    "{} on :{port} is held by something else; left alone",
                    service.name
                ));
            }
            _ => lines.push(format!("{} is not running", service.name)),
        }
    }
    Ok(lines)
}

fn start_services(state: &AppState, stack: &Stack) -> Result<Vec<String>, String> {
    let snap = state
        .snapshot(true, Duration::ZERO)
        .map_err(|e| e.to_string())?;
    let statuses = stack.status(&snap);
    let mut lines = Vec::new();
    for service in stack.start_order(&[]).map_err(|e| e.to_string())? {
        let status = statuses.iter().find(|s| s.name == service.name);
        match status.map(|s| s.state) {
            Some(ServiceState::Running) => {
                lines.push(format!("{} is already running", service.name));
            }
            Some(ServiceState::Conflict) => {
                lines.push(format!(
                    "{} is held by something else; left alone",
                    service.name
                ));
            }
            _ => match spawn_service(service) {
                Ok(()) => lines.push(format!("Started {}", service.name)),
                Err(error) => lines.push(format!("{}: {error}", service.name)),
            },
        }
    }
    Ok(lines)
}

fn spawn_service(service: &Service) -> Result<(), String> {
    let Some(cmd) = service.command.as_deref() else {
        return Err("no command; start it yourself".into());
    };
    if !service.cwd.is_dir() {
        return Err("working directory is missing".into());
    }
    let mut command = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", cmd]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", cmd]);
        c
    };
    command
        .current_dir(&service.cwd)
        .envs(&service.env)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(port) = service.port {
        command.env("PORT", port.to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|_| "couldn't start the command".into())
}
