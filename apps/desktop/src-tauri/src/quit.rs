//! Asking the processes a person chose to quit. The rules and the confirmation token are in
//! `macmetry_sys::quit`; only the desktop app uses them, so the command line and the MCP server stay read-only.

use macmetry_sys::quit::{Plan, Quitter, Signal, Target, signal};
use objc2_app_kit::NSRunningApplication;
use parking_lot::Mutex;
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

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

/// The longest app name a request may carry.
const MAX_NAME: usize = 200;

/// What someone asked to quit from outside the main window: an app by name, or none for the one weighing most,
/// which the window works out from the processes it reads.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ask {
    pub app: Option<String>,
}

/// The question waiting in the main window. It only opens a confirmation there, one at a time.
#[derive(Default)]
pub struct QuitAsked(parking_lot::Mutex<Option<Ask>>);

impl QuitAsked {
    /// Takes the request unless one is already waiting for an answer.
    fn ask(&self, app: Option<&str>) -> bool {
        let app = app.map(str::trim);
        if app.is_some_and(|name| name.is_empty() || name.len() > MAX_NAME) {
            return false;
        }
        let mut waiting = self.0.lock();
        if waiting.is_some() {
            return false;
        }
        *waiting = Some(Ask { app: app.map(str::to_string) });
        true
    }

    fn waiting(&self) -> Option<Ask> {
        self.0.lock().clone()
    }

    fn answered(&self) {
        *self.0.lock() = None;
    }
}

/// Brings the main window forward with the question whether to quit an app. Nothing quits without the click there.
/// `false` when another question is still open, which is brought forward instead.
pub fn request(app: &AppHandle, name: Option<&str>) -> bool {
    let taken = app.state::<QuitAsked>().ask(name);
    crate::window::show_main(app);
    if taken && let Err(e) = app.emit("quit-asked", ()) {
        tracing::warn!("Could not ask about quitting: {e}");
    }
    taken
}

#[tauri::command]
pub fn quit_ask(app: AppHandle, name: String) -> bool {
    request(&app, Some(&name))
}

#[tauri::command]
pub fn quit_asked(asked: State<QuitAsked>) -> Option<Ask> {
    asked.waiting()
}

#[tauri::command]
pub fn quit_answered(asked: State<QuitAsked>) {
    asked.answered();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_question_at_a_time() {
        let asked = QuitAsked::default();
        assert!(!asked.ask(Some("  ")), "no name, no question");
        assert!(asked.ask(Some("Docker")));
        assert!(!asked.ask(None), "the first is still waiting");
        assert_eq!(asked.waiting(), Some(Ask { app: Some("Docker".into()) }));
        asked.answered();
        assert!(asked.ask(None));
        assert_eq!(asked.waiting(), Some(Ask { app: None }));
        assert!(!QuitAsked::default().ask(Some(&"x".repeat(MAX_NAME + 1))));
    }
}
