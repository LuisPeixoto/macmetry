//! The drives' health for the Disk view. It only reads: the drives and the history already recorded.

use crate::state::AppState;
use macmetry_core::health::{DriveDay, DriveHealth, Lifetime, lifetime};
use serde::Serialize;
use tauri::{State, async_runtime};

#[derive(Serialize)]
pub struct DriveReport {
    #[serde(flatten)]
    health: DriveHealth,
    /// One entry per recorded day, oldest first.
    history: Vec<DriveDay>,
    lifetime: Option<Lifetime>,
}

#[tauri::command]
pub async fn drive_health(state: State<'_, AppState>) -> Result<Vec<DriveReport>, String> {
    // Asking a drive can wait on the hardware, so it never runs on the interface's thread.
    let drives = async_runtime::spawn_blocking(macmetry_sys::smart::health)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let guard = state.shared.store.lock();
    drives
        .into_iter()
        .map(|health| {
            let history = match guard.as_ref() {
                Some(store) => store.drive_history(&health.id).map_err(|e| e.to_string())?,
                None => Vec::new(),
            };
            Ok(DriveReport { lifetime: lifetime(&history), history, health })
        })
        .collect()
}
