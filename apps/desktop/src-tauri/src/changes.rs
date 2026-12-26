//! Desktop access to the kept change timeline. Names, ports and times only.

use crate::state::AppState;
use holdmap_core::changes::{self, ChangeEvent};
use tauri::State;

#[tauri::command]
pub fn list_changes(state: State<AppState>, limit: Option<usize>) -> Vec<ChangeEvent> {
    changes::list(state.store.dir(), limit.unwrap_or(40).clamp(1, 200))
}

#[tauri::command]
pub fn record_change(state: State<AppState>, event: ChangeEvent) -> Result<(), String> {
    changes::append(state.store.dir(), event).map_err(|e| e.to_string())
}
