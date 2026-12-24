//! The desktop widgets: one window with the chosen cards, above the desktop icons and behind every other window.

use crate::place::{self, place};
use crate::settings::Settings;
use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// The cards a widget window can hold.
pub const CARDS: [&str; 6] = ["cpu", "memory", "battery", "disk", "temp", "network"];
pub const LABEL: &str = "widgets";

const COLUMNS: usize = 3;
const CARD: (f64, f64) = (150.0, 120.0);
const GAP: f64 = 12.0;
const PADDING: f64 = 8.0;
/// Room above the cards for the handle shown while they can be moved.
const BAR: f64 = 36.0;

/// Whether the window takes the pointer, to be dragged. Never saved: widgets start locked.
static UNLOCKED: AtomicBool = AtomicBool::new(false);

/// The window's size for a number of cards. The page lays them out in the same grid.
pub fn size(cards: usize) -> (f64, f64) {
    let cards = cards.max(1);
    let (columns, rows) = (cards.min(COLUMNS) as f64, cards.div_ceil(COLUMNS) as f64);
    (columns * CARD.0 + (columns - 1.0) * GAP + 2.0 * PADDING, rows * CARD.1 + (rows - 1.0) * GAP + 2.0 * PADDING + BAR)
}

/// Opens, resizes or closes the window to match the settings. Call on the main thread.
pub fn apply(app: &AppHandle, settings: &Settings) {
    let wanted = settings.widgets_enabled && !settings.widgets.is_empty();
    let (width, height) = size(settings.widgets.len());
    match (app.get_webview_window(LABEL), wanted) {
        (Some(window), true) => {
            let _ = window.set_size(LogicalSize::new(width, height));
        }
        (Some(window), false) => {
            place::remember(app, &window);
            UNLOCKED.store(false, Ordering::Relaxed);
            let _ = window.destroy();
        }
        (None, true) => {
            if let Err(e) = open(app, (width, height)) {
                tracing::warn!("Could not open the widgets: {e}");
            }
        }
        (None, false) => {}
    }
}

fn open(app: &AppHandle, size: (f64, f64)) -> tauri::Result<()> {
    let (x, y) = place(place::saved(app, LABEL), size, &place::screens(app));
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("widgets.html".into()))
        .title("macmetry")
        .inner_size(size.0, size.1)
        .position(x, y)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_bottom(true)
        .visible_on_all_workspaces(true)
        .accept_first_mouse(true)
        .skip_taskbar(true)
        .focused(false)
        .build()?;
    window.set_ignore_cursor_events(true)?;
    stay_on_the_desktop(&window)
}

/// Keeps the window where it is through Mission Control and "show desktop", and out of the window cycle.
fn stay_on_the_desktop(window: &WebviewWindow) -> tauri::Result<()> {
    let pointer = window.ns_window()?.cast::<NSWindow>();
    // SAFETY: Tauri hands out the window's own NSWindow, alive as long as `window`, and this runs on the main thread.
    if let Some(native) = unsafe { pointer.as_ref() } {
        native.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
    }
    Ok(())
}

/// Notes where the widgets are, if they are up.
pub fn remember(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        place::remember(app, &window);
    }
}

/// Lets the widgets be dragged, or puts them back to ignoring the pointer and remembers where they ended up.
pub fn set_unlocked(app: &AppHandle, unlocked: bool) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    UNLOCKED.store(unlocked, Ordering::Relaxed);
    let _ = window.set_ignore_cursor_events(!unlocked);
    if unlocked {
        let _ = window.set_focus();
    } else {
        place::remember(app, &window);
    }
    let _ = app.emit("widgets-unlocked", unlocked);
}

#[tauri::command]
pub fn widgets_move(app: AppHandle, unlocked: bool) {
    set_unlocked(&app, unlocked);
}

#[tauri::command]
pub fn widgets_unlocked() -> bool {
    UNLOCKED.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_grows_with_the_cards_three_to_a_row() {
        assert_eq!(size(1), (166.0, 172.0));
        assert_eq!(size(3), (490.0, 172.0));
        assert_eq!(size(4), (490.0, 304.0));
        assert_eq!(size(6), (490.0, 304.0));
        assert_eq!(size(0), size(1));
    }
}
