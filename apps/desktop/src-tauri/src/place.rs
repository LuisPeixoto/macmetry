//! Where the small windows were left. Kept apart from the settings, so saving those never moves a window back.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::state::AppState;

/// The part of a screen, in points.
#[derive(Debug, Clone, Copy)]
pub struct Screen {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// How much of a window must be on a screen for a saved place to still be good.
const MIN_SEEN: f64 = 60.0;
const MARGIN: f64 = 24.0;
/// Room left for the menu bar above a window placed for the first time.
const TOP: f64 = 48.0;

/// The saved place while enough of the window would still be seen, otherwise the top right of the first screen.
pub fn place(saved: Option<(f64, f64)>, (width, height): (f64, f64), screens: &[Screen]) -> (f64, f64) {
    let seen = |(x, y): (f64, f64)| {
        screens.iter().any(|s| {
            let across = (x + width).min(s.x + s.width) - x.max(s.x);
            let down = (y + height).min(s.y + s.height) - y.max(s.y);
            across >= MIN_SEEN.min(width) && down >= MIN_SEEN.min(height)
        })
    };
    if let Some(at) = saved.filter(|at| seen(*at)) {
        return at;
    }
    match screens.first() {
        Some(s) => ((s.x + s.width - width - MARGIN).max(s.x), s.y + TOP),
        None => (MARGIN, TOP),
    }
}

/// The screens in points, the main one first.
pub fn screens(app: &AppHandle) -> Vec<Screen> {
    let points = |m: &tauri::Monitor| {
        let scale = m.scale_factor();
        Screen {
            x: f64::from(m.position().x) / scale,
            y: f64::from(m.position().y) / scale,
            width: f64::from(m.size().width) / scale,
            height: f64::from(m.size().height) / scale,
        }
    };
    let primary = app.primary_monitor().ok().flatten();
    let others = app.available_monitors().unwrap_or_default();
    primary.iter().chain(others.iter()).map(points).collect()
}

fn file(app: &AppHandle) -> PathBuf {
    app.state::<AppState>().shared.settings_path.with_file_name("windows.json")
}

fn read(path: &Path) -> BTreeMap<String, (f64, f64)> {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Where the window called `label` was last left.
pub fn saved(app: &AppHandle, label: &str) -> Option<(f64, f64)> {
    read(&file(app)).get(label).copied()
}

/// Notes where a window is now.
pub fn remember(app: &AppHandle, window: &WebviewWindow) {
    let (Ok(at), Ok(scale)) = (window.outer_position(), window.scale_factor()) else { return };
    let path = file(app);
    let mut all = read(&path);
    all.insert(window.label().to_string(), (f64::from(at.x) / scale, f64::from(at.y) / scale));
    match serde_json::to_vec_pretty(&all) {
        Ok(text) => {
            if let Err(e) = std::fs::write(&path, text) {
                tracing::warn!("Could not save where the window is: {e}");
            }
        }
        Err(e) => tracing::warn!("Could not save where the window is: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Screen = Screen { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 };
    const LEFT: Screen = Screen { x: -1440.0, y: 0.0, width: 1440.0, height: 900.0 };

    #[test]
    fn a_first_window_goes_to_the_top_right() {
        assert_eq!(place(None, (480.0, 300.0), &[MAIN, LEFT]), (1416.0, 48.0));
    }

    #[test]
    fn a_place_on_any_screen_is_kept() {
        assert_eq!(place(Some((-1200.0, 100.0)), (480.0, 300.0), &[MAIN, LEFT]), (-1200.0, 100.0));
        // Half off the edge is still within reach.
        assert_eq!(place(Some((1700.0, 100.0)), (480.0, 300.0), &[MAIN]), (1700.0, 100.0));
    }

    #[test]
    fn a_window_left_on_a_screen_that_is_gone_comes_back() {
        assert_eq!(place(Some((-1200.0, 100.0)), (480.0, 300.0), &[MAIN]), (1416.0, 48.0));
        assert_eq!(place(Some((1900.0, 100.0)), (480.0, 300.0), &[MAIN]), (1416.0, 48.0), "a sliver is not enough");
    }

    #[test]
    fn no_screen_and_a_damaged_file_do_no_harm() {
        assert_eq!(place(Some((10.0, 10.0)), (100.0, 100.0), &[]), (24.0, 48.0));
        assert!(read(Path::new("/nonexistent/windows.json")).is_empty());
    }
}
