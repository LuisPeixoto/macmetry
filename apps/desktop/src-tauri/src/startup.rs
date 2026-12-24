//! What opens with the Mac, and turning the person's own agents off and on. The interface gives only a label; the item
//! is read again before anything is done.

use macmetry_sys::startup::{StartupItem, set_startup_enabled, startup_items};
use std::path::PathBuf;
use std::process::Command;
use tauri::async_runtime;

/// The pane of System Settings where the person manages the rest.
const LOGIN_ITEMS_PANE: &str = "x-apple.systempreferences:com.apple.LoginItems-Settings.extension";

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

#[tauri::command]
pub async fn startup_list() -> Result<Vec<StartupItem>, String> {
    async_runtime::spawn_blocking(|| startup_items(&home())).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn startup_set(label: String, enabled: bool) -> Result<(), String> {
    async_runtime::spawn_blocking(move || set_startup_enabled(&home(), &label, enabled))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn startup_open_settings() -> Result<(), String> {
    let status = Command::new("/usr/bin/open").arg(LOGIN_ITEMS_PANE).status().map_err(|e| e.to_string())?;
    status.success().then_some(()).ok_or_else(|| "System Settings could not be opened.".to_string())
}
