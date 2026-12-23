//! What only the GPU screen asks for: the displays and each process's use of the GPU.

use macmetry_sys::displays::{self, Display};
use macmetry_sys::gpu::{GpuClients, GpuProcess};
use parking_lot::Mutex;
use std::sync::Arc;
use tauri::{State, async_runtime};

#[derive(Clone, Default)]
pub struct GraphicsState(Arc<Mutex<GpuClients>>);

/// `None` when the driver does not report GPU time per process.
#[tauri::command]
pub async fn gpu_processes(state: State<'_, GraphicsState>) -> Result<Option<Vec<GpuProcess>>, String> {
    let clients = state.inner().clone();
    async_runtime::spawn_blocking(move || clients.0.lock().sample().map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn connected_displays() -> Result<Vec<Display>, String> {
    async_runtime::spawn_blocking(|| displays::read().map_err(|e| e.to_string())).await.map_err(|e| e.to_string())?
}
