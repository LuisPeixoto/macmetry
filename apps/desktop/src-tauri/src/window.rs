//! How the windows look and behave: the frosted glass, the theme, the Dock icon and showing the main window.

use crate::settings::Settings;
use crate::state::AppState;
use tauri::{ActivationPolicy, AppHandle, Manager, Theme, WebviewWindow, WebviewWindowBuilder};
use window_vibrancy::{NSVisualEffectMaterial, NSVisualEffectState, apply_vibrancy};

/// Gives a window the macOS frosted-glass background. The page must be transparent where the glass should show.
pub fn apply_glass(window: &WebviewWindow, material: NSVisualEffectMaterial, radius: Option<f64>) {
    if let Err(e) = apply_vibrancy(window, material, Some(NSVisualEffectState::Active), radius) {
        tracing::warn!("Could not apply the frosted glass: {e}");
    }
}

/// The window theme chosen, or none to follow the system.
pub fn theme_of(settings: &Settings) -> Option<Theme> {
    match settings.theme.as_str() {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    }
}

/// Applies the settings that change how the app is presented. Safe to call again whenever they change.
pub fn apply_settings(app: &AppHandle, settings: &Settings) {
    // First, so a window opened here gets the theme below.
    crate::widgets::apply(app, settings);
    crate::compact::apply(app, settings);
    let theme = theme_of(settings);
    for window in app.webview_windows().values() {
        let _ = window.set_theme(theme);
    }
    let policy = if settings.hide_dock_icon { ActivationPolicy::Accessory } else { ActivationPolicy::Regular };
    let _ = app.set_activation_policy(policy);
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_visible(settings.menu_bar_enabled);
    }
    crate::tray::set_language(app, &settings.language);
}

/// The main window, built again from the configuration if it was closed for good: that happens when macmetry is not
/// kept running with its window, and the popover or a widget keeps the app alive. Call on the main thread.
fn main_window(app: &AppHandle) -> tauri::Result<Option<WebviewWindow>> {
    if let Some(window) = app.get_webview_window("main") {
        return Ok(Some(window));
    }
    let Some(config) = app.config().app.windows.iter().find(|w| w.label == "main") else { return Ok(None) };
    let window = WebviewWindowBuilder::from_config(app, config)?.build()?;
    apply_glass(&window, NSVisualEffectMaterial::Sidebar, None);
    let theme = theme_of(&app.state::<AppState>().shared.settings.read());
    let _ = window.set_theme(theme);
    Ok(Some(window))
}

/// Brings the main window forward.
pub fn show_main(app: &AppHandle) {
    match main_window(app) {
        Ok(Some(window)) => {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        Ok(None) => tracing::warn!("There is no main window in the configuration."),
        Err(e) => tracing::warn!("Could not open the main window: {e}"),
    }
    if let Some(popover) = app.get_webview_window("popover") {
        let _ = popover.hide();
    }
}
