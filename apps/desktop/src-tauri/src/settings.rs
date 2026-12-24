//! What the person has chosen: language, theme, refresh rate, the menu bar, history and alerts. Saved as one JSON
//! file in the data folder, written atomically so a crash cannot leave half a file.

use crate::menu_image::CHART_ITEMS;
use crate::widgets::CARDS;
use macmetry_core::alerts::{PRESETS_ADDED_IN_2, PRESETS_ADDED_IN_3, PRESETS_VERSION, Rule, presets};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The readings the menu bar can show, in the order they are offered.
pub const MENU_ITEMS: [&str; 7] = ["cpu", "memory", "temp", "power", "network", "gpu", "battery"];
const MAX_MENU_ITEMS: usize = 6;
const MAX_RULES: usize = 50;
pub const MIN_INTERVAL_MS: u32 = 500;
pub const MAX_INTERVAL_MS: u32 = 5_000;
const MAX_KWH_PRICE: f64 = 1_000_000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `system`, `en` or `pt-BR`.
    pub language: String,
    /// `system`, `dark` or `light`. A new install starts light.
    #[serde(default = "theme_before_light")]
    pub theme: String,
    /// Milliseconds between readings.
    pub interval_ms: u32,
    /// Keep a history in the database.
    pub record_history: bool,
    /// Show the menu bar item.
    pub menu_bar_enabled: bool,
    /// What the menu bar shows, in order (see [`MENU_ITEMS`]).
    pub menu_bar_items: Vec<String>,
    /// Which of those carry a small chart (see [`CHART_ITEMS`]). With none, the menu bar is plain text.
    pub menu_bar_charts: Vec<String>,
    /// Give each reading a menu bar item of its own.
    pub menu_bar_split: bool,
    /// Show cards on the desktop.
    pub widgets_enabled: bool,
    /// Which cards, in order (see [`CARDS`]).
    pub widgets: Vec<String>,
    /// Keep the compact window in front of the others.
    pub compact_on_top: bool,
    /// Talk to paired Macs on the local network. Off unless turned on: it opens a port.
    pub fleet_enabled: bool,
    /// What this Mac is called on the others; empty for its model.
    pub fleet_name: String,
    /// Serve `/metrics` for Prometheus. Off unless turned on.
    pub prometheus_enabled: bool,
    /// Let other machines read it, with a token.
    pub prometheus_network: bool,
    /// Send the readings to an OpenTelemetry collector. Off unless turned on.
    pub otlp_enabled: bool,
    pub otlp_endpoint: String,
    /// Hide the Dock icon and live only in the menu bar.
    pub hide_dock_icon: bool,
    /// Closing the window keeps macmetry running (recording and alerting) in the menu bar.
    pub keep_running: bool,
    /// Show system notifications for alerts.
    pub notifications: bool,
    /// Remember what each app used, by name, in the history.
    pub record_apps: bool,
    /// Time the router and the DNS server while the network screen is open. Off unless turned on: it is the only
    /// thing that sends anything over the network.
    pub network_probe: bool,
    /// Remember the large folders of each disk scan, to say what grew.
    pub remember_scans: bool,
    /// What a kilowatt hour costs. Without it only the energy is shown, never a cost.
    pub kwh_price: Option<f64>,
    /// The ISO 4217 code of the price's currency, such as `BRL`, or empty.
    pub currency: String,
    pub alerts: Vec<Rule>,
    /// Which suggested rules this file has already been offered.
    #[serde(default = "first_presets")]
    pub presets_version: u32,
}

/// What a settings file written before the light default meant when it had no theme: follow the system. Someone
/// who already has a file keeps the look they had.
fn theme_before_light() -> String {
    "system".into()
}

fn first_presets() -> u32 {
    1
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "system".into(),
            theme: "light".into(),
            interval_ms: 1_000,
            record_history: true,
            record_apps: true,
            network_probe: false,
            menu_bar_enabled: true,
            menu_bar_items: vec!["cpu".into(), "temp".into()],
            menu_bar_charts: Vec::new(),
            menu_bar_split: false,
            widgets_enabled: false,
            widgets: CARDS.map(String::from).to_vec(),
            compact_on_top: false,
            fleet_enabled: false,
            fleet_name: String::new(),
            prometheus_enabled: false,
            prometheus_network: false,
            otlp_enabled: false,
            otlp_endpoint: String::new(),
            hide_dock_icon: false,
            keep_running: true,
            notifications: true,
            remember_scans: true,
            kwh_price: None,
            currency: String::new(),
            alerts: presets(),
            presets_version: PRESETS_VERSION,
        }
    }
}

impl Settings {
    /// Adds the suggested rules that did not exist when this file was written. A rule the person deleted later stays
    /// deleted, because the file then records the newer version.
    fn offer_new_presets(mut self) -> Self {
        for (version, added) in [(2, PRESETS_ADDED_IN_2), (3, PRESETS_ADDED_IN_3)] {
            if self.presets_version >= version {
                continue;
            }
            for rule in presets().into_iter().filter(|r| added.contains(&r.id.as_str())) {
                if self.alerts.len() < MAX_RULES && !self.alerts.iter().any(|r| r.id == rule.id) {
                    self.alerts.push(rule);
                }
            }
        }
        self.presets_version = PRESETS_VERSION;
        self
    }

    /// Checks settings that came from outside (the interface, or a file edited by hand) and fixes what can be fixed.
    /// What cannot is an error that says what to change.
    pub fn validated(mut self) -> Result<Self, String> {
        if !matches!(self.language.as_str(), "system" | "en" | "pt-BR") {
            return Err(format!("`{}` is not a language. Use system, en or pt-BR.", self.language));
        }
        if !matches!(self.theme.as_str(), "system" | "dark" | "light") {
            return Err(format!("`{}` is not a theme. Use system, dark or light.", self.theme));
        }
        // With no Dock icon and no menu bar item there would be no way to reach the app at all.
        if self.hide_dock_icon && !self.menu_bar_enabled {
            return Err(
                "The Dock icon can only be hidden while the menu bar item is shown, or macmetry could not be opened."
                    .into(),
            );
        }
        if self.kwh_price.is_some_and(|p| !(0.0..=MAX_KWH_PRICE).contains(&p)) {
            return Err(format!("The price of a kilowatt hour must be a number from 0 to {MAX_KWH_PRICE}."));
        }
        if !self.currency.is_empty()
            && !(self.currency.len() == 3 && self.currency.bytes().all(|b| b.is_ascii_uppercase()))
        {
            return Err(format!("`{}` is not a currency code. Use three capital letters, such as USD.", self.currency));
        }
        self.interval_ms = self.interval_ms.clamp(MIN_INTERVAL_MS, MAX_INTERVAL_MS);
        if let Some(bad) = self.menu_bar_items.iter().find(|i| !MENU_ITEMS.contains(&i.as_str())) {
            return Err(format!("`{bad}` cannot be shown in the menu bar. Choose from: {}.", MENU_ITEMS.join(", ")));
        }
        let mut seen = std::collections::HashSet::new();
        self.menu_bar_items.retain(|i| seen.insert(i.clone()));
        self.menu_bar_items.truncate(MAX_MENU_ITEMS);
        if let Some(bad) = self.menu_bar_charts.iter().find(|i| !CHART_ITEMS.contains(&i.as_str())) {
            return Err(format!("`{bad}` has no menu bar chart. Choose from: {}.", CHART_ITEMS.join(", ")));
        }
        seen.clear();
        self.menu_bar_charts.retain(|i| seen.insert(i.clone()));
        if let Some(bad) = self.widgets.iter().find(|i| !CARDS.contains(&i.as_str())) {
            return Err(format!("`{bad}` is not a widget. Choose from: {}.", CARDS.join(", ")));
        }
        seen.clear();
        self.widgets.retain(|i| seen.insert(i.clone()));
        if !self.fleet_name.is_empty() {
            self.fleet_name = macmetry_fleet::clean_name(&self.fleet_name);
        }
        self.otlp_endpoint = self.otlp_endpoint.trim().to_string();
        if self.otlp_enabled {
            macmetry_fleet::otlp_url(&self.otlp_endpoint).map_err(|e| e.to_string())?;
        }
        if self.alerts.len() > MAX_RULES {
            return Err(format!("There can be at most {MAX_RULES} alert rules."));
        }
        let mut ids = std::collections::HashSet::new();
        for rule in &self.alerts {
            rule.validate()?;
            if !ids.insert(rule.id.clone()) {
                return Err(format!("Two alert rules share the id `{}`.", rule.id));
            }
        }
        Ok(self)
    }
}

/// Reads the settings. A missing or unreadable file gives the defaults, so a damaged file never keeps the app from
/// starting; the next save replaces it.
pub fn load(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .and_then(|s| s.offer_new_presets().validated().ok())
        .unwrap_or_default()
}

/// Writes the settings to a temporary file and renames it over the real one.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use macmetry_core::Metric;

    #[test]
    fn defaults_are_valid_and_safe() {
        let s = Settings::default().validated().unwrap();
        assert_eq!(s.interval_ms, 1_000);
        assert_eq!(s.theme, "light", "a new install starts light");
        assert!(s.keep_running && s.record_history && s.record_apps);
        assert!(!s.network_probe && !s.fleet_enabled, "nothing is sent or listened for unless asked");
        assert!(!s.prometheus_enabled && !s.prometheus_network && !s.otlp_enabled);
        assert_eq!(s.alerts.iter().filter(|r| r.enabled).count(), 3, "only the protective alerts start on");
    }

    #[test]
    fn a_file_from_0_7_keeps_its_menu_bar_as_text() {
        let old: Settings = serde_json::from_str(r#"{"menu_bar_items":["memory","cpu","gpu","temp"]}"#).unwrap();
        let old = old.validated().unwrap();
        assert_eq!(old.menu_bar_items, ["memory", "cpu", "gpu", "temp"]);
        assert!(old.menu_bar_charts.is_empty() && !old.menu_bar_split, "no chart or new item appears on its own");
    }

    #[test]
    fn widgets_start_off_and_refuse_unknown_cards() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(!old.widgets_enabled, "nothing appears on the desktop on its own");
        let twice = Settings { widgets: vec!["disk".into(), "disk".into()], ..Default::default() };
        assert_eq!(twice.validated().unwrap().widgets, ["disk"]);
        let bad = Settings { widgets: vec!["fans".into()], ..Default::default() };
        assert!(bad.validated().unwrap_err().contains("not a widget"));
    }

    #[test]
    fn charts_are_only_for_readings_that_have_one() {
        let s = Settings { menu_bar_charts: vec!["cpu".into(), "cpu".into(), "network".into()], ..Default::default() };
        assert_eq!(s.validated().unwrap().menu_bar_charts, ["cpu", "network"]);
        let bad = Settings { menu_bar_charts: vec!["temp".into()], ..Default::default() };
        assert!(bad.validated().unwrap_err().contains("no menu bar chart"));
    }

    #[test]
    fn rejects_unknown_choices_with_a_reason() {
        assert!(
            Settings { language: "fr".into(), ..Default::default() }
                .validated()
                .unwrap_err()
                .contains("not a language")
        );
        assert!(
            Settings { theme: "neon".into(), ..Default::default() }.validated().unwrap_err().contains("not a theme")
        );
        assert!(
            Settings { menu_bar_items: vec!["fans".into()], ..Default::default() }
                .validated()
                .unwrap_err()
                .contains("cpu, memory")
        );
    }

    #[test]
    fn a_price_is_optional_and_must_make_sense() {
        let s = Settings::default();
        assert_eq!((s.kwh_price, s.currency.as_str()), (None, ""), "no price until the person gives one");
        let priced = Settings { kwh_price: Some(0.96), currency: "BRL".into(), ..Default::default() };
        assert!(priced.validated().is_ok());
        for price in [-1.0, f64::NAN, f64::INFINITY, 2e6] {
            let bad = Settings { kwh_price: Some(price), ..Default::default() };
            assert!(bad.validated().unwrap_err().contains("kilowatt hour"), "{price}");
        }
        for code in ["r$", "brl", "EURO"] {
            let bad = Settings { currency: code.into(), ..Default::default() };
            assert!(bad.validated().unwrap_err().contains("currency code"), "{code}");
        }
    }

    #[test]
    fn the_app_always_stays_reachable() {
        let hidden = Settings { hide_dock_icon: true, menu_bar_enabled: false, ..Default::default() };
        assert!(hidden.validated().unwrap_err().contains("menu bar"));
        assert!(Settings { hide_dock_icon: true, menu_bar_enabled: true, ..Default::default() }.validated().is_ok());
        assert!(
            Settings { hide_dock_icon: false, menu_bar_enabled: false, ..Default::default() }.validated().is_ok(),
            "the Dock icon is then the way in"
        );
    }

    #[test]
    fn clamps_the_interval_and_trims_the_menu_bar() {
        assert_eq!(Settings { interval_ms: 1, ..Default::default() }.validated().unwrap().interval_ms, MIN_INTERVAL_MS);
        assert_eq!(
            Settings { interval_ms: 999_999, ..Default::default() }.validated().unwrap().interval_ms,
            MAX_INTERVAL_MS
        );
        let many = ["cpu", "cpu", "memory", "temp", "power", "network", "gpu", "battery"].map(String::from).to_vec();
        let s = Settings { menu_bar_items: many, ..Default::default() }.validated().unwrap();
        assert_eq!(
            s.menu_bar_items,
            ["cpu", "memory", "temp", "power", "network", "gpu"],
            "duplicates dropped, at most six"
        );
    }

    #[test]
    fn rejects_bad_alert_rules() {
        let mut rule = presets().remove(0);
        rule.threshold = f64::NAN;
        assert!(Settings { alerts: vec![rule], ..Default::default() }.validated().is_err());
        let a = presets().remove(0);
        assert!(
            Settings { alerts: vec![a.clone(), a], ..Default::default() }
                .validated()
                .unwrap_err()
                .contains("share the id")
        );
        let flood: Vec<Rule> =
            (0..60).map(|i| Rule { id: format!("r{i}"), metric: Metric::CpuTotal, ..presets().remove(0) }).collect();
        assert!(Settings { alerts: flood, ..Default::default() }.validated().unwrap_err().contains("at most"));
    }

    #[test]
    fn an_older_file_is_offered_the_new_rules_once() {
        let path = tempfile_dir().join("settings.json");
        let mine = presets().remove(0);
        let old = serde_json::json!({ "alerts": [mine] });
        std::fs::write(&path, old.to_string()).unwrap();
        let mut loaded = load(&path);
        assert_eq!(loaded.alerts.len(), 1 + PRESETS_ADDED_IN_2.len() + PRESETS_ADDED_IN_3.len());
        loaded.alerts.retain(|r| r.id != "drive_hot");
        save(&path, &loaded).unwrap();
        assert!(!load(&path).alerts.iter().any(|r| r.id == "drive_hot"), "a deleted rule stays deleted");
    }

    #[test]
    fn saves_and_loads_what_was_chosen() {
        let dir = tempfile_dir();
        let path = dir.join("settings.json");
        let chosen = Settings {
            language: "pt-BR".into(),
            theme: "dark".into(),
            interval_ms: 2_000,
            hide_dock_icon: true,
            ..Default::default()
        };
        save(&path, &chosen).unwrap();
        assert_eq!(load(&path), chosen);
        assert!(!path.with_extension("json.tmp").exists(), "no temporary file is left behind");
    }

    #[test]
    fn a_missing_or_damaged_file_gives_the_defaults() {
        let dir = tempfile_dir();
        assert_eq!(load(&dir.join("nope.json")), Settings::default());
        let broken = dir.join("broken.json");
        std::fs::write(&broken, "{ not json").unwrap();
        assert_eq!(load(&broken), Settings::default());
        let invalid = dir.join("invalid.json");
        std::fs::write(&invalid, r#"{ "language": "klingon" }"#).unwrap();
        assert_eq!(load(&invalid), Settings::default(), "settings that fail validation are not used");
    }

    #[test]
    fn a_file_from_an_older_version_gets_the_new_fields() {
        let dir = tempfile_dir();
        let old = dir.join("old.json");
        std::fs::write(&old, r#"{ "theme": "light", "interval_ms": 2000 }"#).unwrap();
        let s = load(&old);
        assert_eq!((s.theme.as_str(), s.interval_ms), ("light", 2000));
        assert!(s.keep_running && !s.alerts.is_empty(), "fields the file lacks take their defaults");
    }

    #[test]
    fn a_file_without_a_theme_keeps_following_the_system() {
        let dir = tempfile_dir();
        let old = dir.join("old.json");
        std::fs::write(&old, r#"{ "interval_ms": 2000 }"#).unwrap();
        assert_eq!(load(&old).theme, "system", "nobody's window changes colour on update");
        assert_eq!(load(&dir.join("missing.json")).theme, "light", "a first launch is light");
    }

    /// A folder that is removed when the test ends (the desktop crate has no `tempfile` dependency to keep it small).
    fn tempfile_dir() -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "macmetry-settings-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
