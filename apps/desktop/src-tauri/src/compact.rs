//! A small window with the four numbers most looked at, which can stay in front of everything.

use crate::place::{self, place};
use crate::settings::Settings;
use crate::state::AppState;
use crate::window::apply_glass;
use tauri::{AppHandle, Manager, Theme, WebviewUrl, WebviewWindowBuilder};
use window_vibrancy::NSVisualEffectMaterial;

pub const LABEL: &str = "compact";
const SIZE: (f64, f64) = (360.0, 96.0);

/// Shows the window, opening it if it is not there.
pub fn open(app: &AppHandle) {
    if let Some(popover) = app.get_webview_window("popover") {
        let _ = popover.hide();
    }
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    if let Err(e) = build(app) {
        tracing::warn!("Could not open the compact window: {e}");
    }
}

fn build(app: &AppHandle) -> tauri::Result<()> {
    let settings = app.state::<AppState>().shared.settings.read().clone();
    let (x, y) = place(place::saved(app, LABEL), SIZE, &place::screens(app));
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("compact.html".into()))
        .title("macmetry")
        .inner_size(SIZE.0, SIZE.1)
        .position(x, y)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .accept_first_mouse(true)
        .always_on_top(settings.compact_on_top)
        .theme(match settings.theme.as_str() {
            "dark" => Some(Theme::Dark),
            "light" => Some(Theme::Light),
            _ => None,
        })
        .build()?;
    apply_glass(&window, NSVisualEffectMaterial::HudWindow, Some(14.0));
    Ok(())
}

/// Keeps an open window in front, or not, as chosen.
pub fn apply(app: &AppHandle, settings: &Settings) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.set_always_on_top(settings.compact_on_top);
    }
}

/// Notes where the window is, if it is open.
pub fn remember(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        place::remember(app, &window);
    }
}

// Asynchronous so the window is not built from inside the call of the page asking for it. The building itself goes
// to the main thread, which the frosted glass needs.
#[tauri::command]
pub async fn compact_open(app: AppHandle) {
    let handle = app.clone();
    if let Err(e) = app.run_on_main_thread(move || open(&handle)) {
        tracing::warn!("Could not open the compact window: {e}");
    }
}

#[tauri::command]
pub async fn compact_close(app: AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        place::remember(&app, &window);
        let _ = window.destroy();
    }
}
