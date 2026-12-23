//! Asking the processes a person chose to quit. The rules and the confirmation token are in
//! `macmetry_sys::quit`; only the desktop app uses them, so the command line and the MCP server stay read-only.

use macmetry_sys::quit::{Plan, Quitter, Signal, Target, signal};
use objc2_app_kit::NSRunningApplication;
use parking_lot::Mutex;
use serde::Serialize;
use std::sync::Arc;
use tauri::State;

#[derive(Clone, Default)]
pub struct QuitState(Arc<Mutex<Quitter>>);

#[derive(Debug, Serialize)]
pub struct Sent {
    pub pid: i32,
    pub name: String,
    pub error: Option<String>,
}

/// Asks an app to quit the way the Dock does, so it can save its work. `false` when it is not one the system knows.
fn ask_app(pid: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid).is_some_and(|app| app.terminate())
}

/// An app's own program is asked to quit and takes its helpers with it, so the helpers are only signalled when no app
/// is among the targets.
fn send(targets: Vec<Target>, force: bool) -> Vec<Sent> {
    let has_app = targets.iter().any(|t| t.app);
    targets
        .into_iter()
        .filter(|t| force || !has_app || t.app)
        .map(|t| {
            let result = if force {
                signal(&t, Signal::Kill)
            } else if t.app && ask_app(t.pid) {
                Ok(())
            } else {
                signal(&t, Signal::Terminate)
            };
            Sent { pid: t.pid, name: t.name, error: result.err() }
        })
        .collect()
}

/// Checks what the person chose. Quitting needs the token this returns.
#[tauri::command]
pub fn quit_plan(quit: State<QuitState>, pids: Vec<i32>, force: bool) -> Result<Plan, String> {
    quit.0.lock().plan(&pids, force)
}

#[tauri::command]
pub fn quit_execute(quit: State<QuitState>, token: String) -> Result<Vec<Sent>, String> {
    let (targets, force) = quit.0.lock().confirm(&token)?;
    Ok(send(targets, force))
}
