//! The menu bar item and the popover that opens under it.

use crate::menu_image::{self, Segment};
use crate::settings::MENU_ITEMS;
use crate::state::AppState;
use crate::window::{apply_glass, show_main};
use objc2::MainThreadMarker;
use objc2_app_kit::NSAccessibility;
use objc2_foundation::NSString;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, PhysicalPosition, Rect, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use window_vibrancy::NSVisualEffectMaterial;

const POPOVER_WIDTH: f64 = 340.0;
const POPOVER_HEIGHT: f64 = 480.0;
/// A click on the icon while the popover is open first takes focus away from it (which hides it) and then arrives
/// as a click; this window of time keeps that click from opening it again.
const REOPEN_GUARD_MS: u64 = 250;

static LAST_HIDDEN_MS: AtomicU64 = AtomicU64::new(0);

const ICON_PNG: &[u8] = include_bytes!("../icons/tray.png");

/// What a menu bar item shows beside or instead of the icon.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Readings {
    #[default]
    Nothing,
    /// Text.
    Text(String),
    /// Text and charts as one picture, with the text for VoiceOver.
    Picture { segments: Vec<Segment>, spoken: String },
}

/// Everything macmetry has in the menu bar. Kept so it is only redrawn when it changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bar {
    /// The item with the mark.
    pub main: Readings,
    /// One more item for each reading, in the order chosen, when they are asked to be apart.
    pub split: Vec<(String, Readings)>,
    /// The readings chosen, which is what the place macOS remembers for each item depends on.
    pub order: String,
}

fn split_id(item: &str) -> String {
    format!("reading-{item}")
}

/// Puts `next` in the menu bar if it differs from what is there.
pub fn show(app: &AppHandle, shown: &mut Bar, next: Bar) {
    if *shown == next {
        return;
    }
    let old = std::mem::replace(shown, next.clone());
    let handle = app.clone();
    // Status items belong to the main thread.
    if let Err(e) = app.run_on_main_thread(move || apply(&handle, &old, &next)) {
        tracing::warn!("Could not update the menu bar: {e}");
    }
}

fn apply(app: &AppHandle, old: &Bar, new: &Bar) {
    if old.main != new.main
        && let Some(tray) = app.tray_by_id("main")
    {
        set_readings(&tray, &old.main, &new.main, Some(ICON_PNG));
    }
    let same_items = old.order == new.order && old.split.iter().map(|s| &s.0).eq(new.split.iter().map(|s| &s.0));
    if same_items {
        for ((item, was), (_, now)) in old.split.iter().zip(&new.split) {
            if was != now
                && let Some(tray) = app.tray_by_id(&split_id(item))
            {
                set_readings(&tray, was, now, None);
            }
        }
        return;
    }
    for (item, _) in &old.split {
        drop(app.remove_tray_by_id(&split_id(item)));
    }
    let language = app.state::<AppState>().shared.settings.read().language.clone();
    // macOS puts each new item to the left of the ones before it.
    for (item, readings) in new.split.iter().rev() {
        match build_item(app, item, &new.order, &language) {
            Ok(tray) => set_readings(&tray, &Readings::Nothing, readings, None),
            Err(e) => tracing::warn!("Could not add a menu bar item: {e}"),
        }
    }
}

/// An item for one reading. It opens the same popover and menu as the main one.
fn build_item(app: &AppHandle, item: &str, order: &str, language: &str) -> tauri::Result<TrayIcon> {
    let tray = TrayIconBuilder::with_id(split_id(item))
        .menu(&build_menu(app, language)?)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(on_click)
        .build(app)?;
    // The name macOS saves a ⌘-drag under. It changes with the order chosen in the app, which then wins again.
    let name = format!("macmetry.{item}@{order}");
    let _ = tray.with_inner_tray_icon(move |inner| {
        if let Some(status) = inner.ns_status_item() {
            status.setAutosaveName(Some(&NSString::from_str(&name)));
        }
    });
    Ok(tray)
}

/// Changes one item from `was` to `now`. `mark` is the app's icon, for the item that carries it.
fn set_readings(tray: &TrayIcon, was: &Readings, now: &Readings, mark: Option<&[u8]>) {
    let was_picture = matches!(was, Readings::Picture { .. });
    let spoken = match now {
        Readings::Nothing => {
            restore_icon(tray, was_picture && mark.is_some());
            let _ = tray.set_title(None::<&str>);
            "macmetry".to_string()
        }
        Readings::Text(text) => {
            restore_icon(tray, was_picture && mark.is_some());
            if was_picture && mark.is_none() {
                let _ = tray.set_icon(None);
            }
            let _ = tray.set_title(Some(text.as_str()));
            format!("macmetry: {text}")
        }
        Readings::Picture { segments, spoken } => {
            // A picture that cannot be drawn leaves what there was.
            let Some((pixels, width, height)) = menu_image::draw(mark, segments) else { return };
            if !was_picture {
                let _ = tray.set_title(None::<&str>);
            }
            let _ = tray.set_icon_with_as_template(Some(Image::new_owned(pixels, width, height)), true);
            format!("macmetry: {spoken}")
        }
    };
    let _ = tray.with_inner_tray_icon(move |inner| {
        let Some(mtm) = MainThreadMarker::new() else { return };
        if let Some(button) = inner.ns_status_item().and_then(|item| item.button(mtm)) {
            button.setAccessibilityLabel(Some(&NSString::from_str(&spoken)));
        }
    });
}

fn restore_icon(tray: &TrayIcon, needed: bool) {
    if needed && let Ok(icon) = Image::from_bytes(ICON_PNG) {
        let _ = tray.set_icon_with_as_template(Some(icon), true);
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The labels of the menu, in the chosen language.
fn labels(language: &str) -> (&'static str, &'static str, &'static str) {
    if language == "pt-BR" {
        ("Abrir macmetry", "Janela compacta", "Sair do macmetry")
    } else {
        ("Open macmetry", "Compact window", "Quit macmetry")
    }
}

fn build_menu(app: &AppHandle, language: &str) -> tauri::Result<Menu<tauri::Wry>> {
    let (open, compact, quit) = labels(language);
    let open = MenuItem::with_id(app, "open", open, true, None::<&str>)?;
    let compact = MenuItem::with_id(app, "compact", compact, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit, true, Some("Cmd+Q"))?;
    Menu::with_items(app, &[&open, &compact, &PredefinedMenuItem::separator(app)?, &quit])
}

/// Switches the menus to another language.
pub fn set_language(app: &AppHandle, language: &str) {
    let ids = std::iter::once("main".to_string()).chain(MENU_ITEMS.iter().map(|i| split_id(i)));
    for id in ids {
        if let Some(tray) = app.tray_by_id(&id)
            && let Ok(menu) = build_menu(app, language)
        {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

pub fn setup(app: &AppHandle, language: &str) -> tauri::Result<()> {
    let popover = WebviewWindowBuilder::new(app, "popover", WebviewUrl::App("popover.html".into()))
        .title("macmetry")
        .inner_size(POPOVER_WIDTH, POPOVER_HEIGHT)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()?;
    apply_glass(&popover, NSVisualEffectMaterial::HudWindow, Some(14.0));
    let hiding = popover.clone();
    popover.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            LAST_HIDDEN_MS.store(now_ms(), Ordering::Relaxed);
            let _ = hiding.hide();
        }
    });

    TrayIconBuilder::with_id("main")
        .icon(Image::from_bytes(ICON_PNG)?)
        .icon_as_template(true)
        .menu(&build_menu(app, language)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "compact" => crate::compact::open(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(on_click)
        .build(app)?;
    Ok(())
}

fn on_click(tray: &TrayIcon, event: TrayIconEvent) {
    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = event {
        toggle_popover(tray.app_handle(), rect);
    }
}

/// The left edge that puts a popover of `width` centred under an icon, kept inside the screen.
pub fn popover_left(icon_left: f64, icon_width: f64, width: f64, screen_left: f64, screen_width: f64) -> f64 {
    let centred = icon_left + icon_width / 2.0 - width / 2.0;
    let margin = 8.0;
    centred.clamp(screen_left + margin, (screen_left + screen_width - width - margin).max(screen_left + margin))
}

fn toggle_popover(app: &AppHandle, rect: Rect) {
    let Some(popover) = app.get_webview_window("popover") else { return };
    if popover.is_visible().unwrap_or(false) {
        let _ = popover.hide();
        return;
    }
    if now_ms().saturating_sub(LAST_HIDDEN_MS.load(Ordering::Relaxed)) < REOPEN_GUARD_MS {
        return;
    }
    let scale = popover.scale_factor().unwrap_or(2.0);
    let (icon, size) = (rect.position.to_physical::<f64>(scale), rect.size.to_physical::<f64>(scale));
    let width = POPOVER_WIDTH * scale;
    let (screen_left, screen_width) = app
        .monitor_from_point(icon.x, icon.y)
        .ok()
        .flatten()
        .map(|m| (f64::from(m.position().x), f64::from(m.size().width)))
        .unwrap_or((0.0, f64::MAX / 4.0));
    let x = popover_left(icon.x, size.width, width, screen_left, screen_width);
    let y = icon.y + size.height + 6.0 * scale;
    let _ = popover.set_position(PhysicalPosition::new(x, y));
    let _ = popover.show();
    let _ = popover.set_focus();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centres_the_popover_under_the_icon() {
        assert_eq!(popover_left(1000.0, 40.0, 340.0, 0.0, 1920.0), 850.0);
    }

    #[test]
    fn keeps_it_on_the_screen() {
        // An icon near the right edge: the popover would hang off it, so it stops 8 points short.
        assert_eq!(popover_left(1900.0, 20.0, 340.0, 0.0, 1920.0), 1920.0 - 340.0 - 8.0);
        // An icon at the left edge of a second screen that starts at 1920.
        assert_eq!(popover_left(1925.0, 20.0, 340.0, 1920.0, 1920.0), 1928.0);
    }

    #[test]
    fn a_screen_narrower_than_the_popover_does_not_panic() {
        assert_eq!(popover_left(50.0, 10.0, 340.0, 0.0, 200.0), 8.0);
    }

    #[test]
    fn the_menu_speaks_the_chosen_language() {
        assert_eq!(labels("pt-BR"), ("Abrir macmetry", "Janela compacta", "Sair do macmetry"));
        assert_eq!(labels("en"), ("Open macmetry", "Compact window", "Quit macmetry"));
        assert_eq!(labels("system"), ("Open macmetry", "Compact window", "Quit macmetry"));
    }
}
