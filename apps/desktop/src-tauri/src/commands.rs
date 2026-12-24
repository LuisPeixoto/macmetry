//! What the interface can ask for. Every command returns a plain `Result<T, String>` whose error is a sentence a
//! person can read.

use crate::engine::AlertPayload;
use crate::network::{self, Latency};
use crate::settings::{self, Settings};
use crate::shortcuts;
use crate::state::{AppState, LivePoint};
use macmetry_core::peripherals::Peripherals;
use macmetry_core::report::Report;
use macmetry_core::series::{to_csv, to_json};
use macmetry_core::traffic::speeds;
use macmetry_core::{AppSpeed, Connection, Diagnosis, Forecast, Happening, NetworkLink, group_by_app};
use macmetry_core::{Drain, HeatColumn, KeepingAwake, Metric, Series, Snapshot, SystemInfo, Unit};
use macmetry_store::{AppAt, AppMeasure, NetworkUsage, PeriodStats};
use macmetry_store::{AppEnergy, AppGrowth, AppPoint, AppTotal, BatteryDay, DayBytes, DayEnergy, diagnose_now};
use macmetry_sys::accessories;
use macmetry_sys::awake;
use macmetry_sys::connection;
use macmetry_sys::reports;
use macmetry_sys::sampler::Capabilities;
use macmetry_sys::space::{self, Snapshots};
use macmetry_sys::system::utc_offset_ms;
use serde::Serialize;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// The most points a "usual" line is asked for at once.
const MAX_USUAL_TIMES: usize = 1_000;

#[derive(Serialize)]
pub struct MetricInfo {
    key: &'static str,
    label: &'static str,
    unit: Unit,
}

#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    system: SystemInfo,
    capabilities: Capabilities,
    metrics: Vec<MetricInfo>,
    data_dir: String,
}

#[derive(Serialize)]
pub struct HistoryStats {
    raw_rows: u64,
    minute_rows: u64,
    oldest_ms: Option<u64>,
    newest_ms: Option<u64>,
    file_bytes: u64,
}

#[tauri::command]
pub fn app_info(state: State<AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        system: state.shared.system.clone(),
        capabilities: state.shared.capabilities,
        metrics: Metric::ALL.iter().map(|m| MetricInfo { key: m.key(), label: m.label(), unit: m.unit() }).collect(),
        data_dir: macmetry_store::data_dir().display().to_string(),
    }
}

#[tauri::command]
pub fn latest(state: State<AppState>) -> Option<Snapshot> {
    state.shared.latest.read().clone()
}

/// The last `count` live points (at most the buffer holds), oldest first.
#[tauri::command]
pub fn recent(state: State<AppState>, count: usize) -> Vec<LivePoint> {
    let live = state.shared.live.lock();
    let skip = live.len().saturating_sub(count.min(crate::state::LIVE_CAPACITY));
    live.iter().skip(skip).cloned().collect()
}

/// How busy each core was in each of the last sixty minutes.
#[tauri::command]
pub fn core_heat(state: State<AppState>) -> Vec<HeatColumn> {
    state.shared.heat.lock().columns()
}

fn parse_metrics(keys: &[String]) -> Result<Vec<Metric>, String> {
    if keys.is_empty() || keys.len() > 12 {
        return Err("Choose between 1 and 12 metrics.".into());
    }
    keys.iter().map(|k| Metric::from_key(k).ok_or_else(|| format!("`{k}` is not a metric."))).collect()
}

fn query_all(
    state: &AppState,
    metrics: &[Metric],
    from_ms: u64,
    to_ms: u64,
    max_points: usize,
) -> Result<Vec<Series>, String> {
    let guard = state.shared.store.lock();
    let store = guard.as_ref().ok_or("The history is not available.")?;
    metrics.iter().map(|&m| store.query(m, from_ms, to_ms, max_points).map_err(|e| e.to_string())).collect()
}

#[tauri::command]
pub fn query_history(
    state: State<AppState>,
    metrics: Vec<String>,
    from_ms: u64,
    to_ms: u64,
    max_points: usize,
) -> Result<Vec<Series>, String> {
    query_all(&state, &parse_metrics(&metrics)?, from_ms, to_ms, max_points)
}

#[tauri::command]
pub fn history_stats(state: State<AppState>) -> Result<HistoryStats, String> {
    let guard = state.shared.store.lock();
    let stats = guard.as_ref().ok_or("The history is not available.")?.stats().map_err(|e| e.to_string())?;
    Ok(HistoryStats {
        raw_rows: stats.raw_rows,
        minute_rows: stats.minute_rows,
        oldest_ms: stats.oldest_ms,
        newest_ms: stats.newest_ms,
        file_bytes: stats.file_bytes,
    })
}

#[tauri::command]
pub fn clear_history(state: State<AppState>) -> Result<(), String> {
    let guard = state.shared.store.lock();
    guard.as_ref().ok_or("The history is not available.")?.clear().map_err(|e| e.to_string())
}

/// Forgets what every app used, and keeps the rest of the history.
#[tauri::command]
pub fn clear_apps(state: State<AppState>) -> Result<(), String> {
    let guard = state.shared.store.lock();
    guard.as_ref().ok_or("The history is not available.")?.clear_apps().map_err(|e| e.to_string())
}

/// Whether the open screen lists every process, or only needs the busiest ones.
#[tauri::command]
pub fn set_all_processes(state: State<AppState>, on: bool) {
    state.shared.all_processes.store(on, Ordering::Relaxed);
}

/// What one app used between two times.
#[tauri::command]
pub fn app_history(
    state: State<AppState>,
    name: String,
    from_ms: u64,
    to_ms: u64,
    max_points: usize,
) -> Result<Vec<AppPoint>, String> {
    let guard = state.shared.store.lock();
    let store = guard.as_ref().ok_or("The history is not available.")?;
    store.app_series(&name, from_ms, to_ms, max_points).map_err(|e| e.to_string())
}

/// The apps that used the most energy between two times, where the Mac counts it.
#[tauri::command]
pub fn app_energy(state: State<AppState>, from_ms: u64, to_ms: u64) -> Result<Vec<AppEnergy>, String> {
    let guard = state.shared.store.lock();
    let store = guard.as_ref().ok_or("The history is not available.")?;
    store.app_energy(from_ms, to_ms, 8).map_err(|e| e.to_string())
}

/// The apps whose memory only climbed between two times.
#[tauri::command]
pub fn app_growth(state: State<AppState>, from_ms: u64, to_ms: u64) -> Result<Vec<AppGrowth>, String> {
    let guard = state.shared.store.lock();
    let store = guard.as_ref().ok_or("The history is not available.")?;
    store.growing_apps(from_ms, to_ms).map_err(|e| e.to_string())
}

/// What the disk screen shows above its tabs, beyond the live readings.
#[derive(Debug, Serialize)]
pub struct DiskSummary {
    pub purgeable: Option<u64>,
    pub snapshots: Option<Snapshots>,
    pub days: Vec<DayBytes>,
    pub apps: Vec<AppTotal>,
}

/// `offset_ms` is what to add to UTC for the person's time, and `midnight_ms` the start of their day.
#[tauri::command]
pub async fn disk_summary(state: State<'_, AppState>, offset_ms: i64, midnight_ms: u64) -> Result<DiskSummary, String> {
    let (purgeable, snapshots) = tauri::async_runtime::spawn_blocking(|| (space::purgeable(), space::snapshots()))
        .await
        .map_err(|e| e.to_string())?;
    let guard = state.shared.store.lock();
    let (mut days, mut apps) = (Vec::new(), Vec::new());
    if let Some(store) = guard.as_ref() {
        days = store.daily_bytes(Metric::DiskWriteBps, 0, offset_ms).map_err(|e| e.to_string())?;
        apps = store.app_totals(midnight_ms, u64::MAX / 2, 6).map_err(|e| e.to_string())?;
    }
    Ok(DiskSummary { purgeable, snapshots, days, apps })
}

/// The energy of each recorded day. `offset_ms` is what to add to UTC for the person's time.
#[tauri::command]
pub fn daily_energy(state: State<AppState>, offset_ms: i64) -> Result<Vec<DayEnergy>, String> {
    let guard = state.shared.store.lock();
    let store = guard.as_ref().ok_or("The history is not available.")?;
    store.daily_energy(0, offset_ms).map_err(|e| e.to_string())
}

/// The battery's health on each recorded day.
#[tauri::command]
pub fn battery_history(state: State<AppState>) -> Result<Vec<BatteryDay>, String> {
    let guard = state.shared.store.lock();
    let store = guard.as_ref().ok_or("The history is not available.")?;
    store.battery_history().map_err(|e| e.to_string())
}

/// How fast the battery has been going down.
#[tauri::command]
pub fn battery_drain(state: State<AppState>) -> Result<Drain, String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let guard = state.shared.store.lock();
    let store = guard.as_ref().ok_or("The history is not available.")?;
    store.battery_drain(now).map_err(|e| e.to_string())
}

/// Why the Mac may be slow now. Async: it reads a month of history.
#[tauri::command]
pub async fn diagnose(state: State<'_, AppState>) -> Result<Diagnosis, String> {
    let Some(snapshot) = state.shared.latest.read().clone() else { return Ok(Diagnosis::default()) };
    let apps = group_by_app(&state.shared.processes.lock());
    let guard = state.shared.store.lock();
    diagnose_now(guard.as_ref(), snapshot, &apps, utc_offset_ms()).map_err(|e| e.to_string())
}

/// What this Mac usually shows for `metric` at the time of day of each of `times`.
#[tauri::command]
pub async fn usual(state: State<'_, AppState>, metric: String, times: Vec<u64>) -> Result<Vec<Option<f64>>, String> {
    let metric = parse_metrics(std::slice::from_ref(&metric))?[0];
    let offset = utc_offset_ms();
    let guard = state.shared.store.lock();
    let Some(store) = guard.as_ref() else { return Ok(vec![None; times.len()]) };
    let mut hours = HashMap::new();
    times
        .into_iter()
        .take(MAX_USUAL_TIMES)
        .map(|at| {
            let hour = at.saturating_add_signed(offset) / 3_600_000;
            let value = match hours.entry(hour) {
                Entry::Occupied(known) => *known.get(),
                Entry::Vacant(new) => {
                    let found = store.normals(&[metric], at, offset).map_err(|e| e.to_string())?;
                    *new.insert(found.get(&metric).map(|n| n.median))
                }
            };
            Ok(value)
        })
        .collect()
}

/// What happened between two times, oldest first: what the history holds, and macOS's crash and panic reports.
#[tauri::command]
pub async fn timeline(state: State<'_, AppState>, from_ms: u64, to_ms: u64) -> Result<Vec<Happening>, String> {
    let mut found = match state.shared.store.lock().as_ref() {
        Some(store) => store.timeline(from_ms, to_ms, utc_offset_ms()).map_err(|e| e.to_string())?,
        None => Vec::new(),
    };
    found.extend(reports::since(from_ms).into_iter().filter(|h| h.ts_ms <= to_ms));
    found.sort_by_key(|h| h.ts_ms);
    Ok(found)
}

/// The last `days` days beside the `days` before them.
#[tauri::command]
pub async fn compare(state: State<'_, AppState>, days: u32) -> Result<[PeriodStats; 2], String> {
    // The history keeps 30 days, so each side can hold at most half.
    let span = u64::from(days.clamp(1, 15)) * 86_400_000;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let reports = reports::since(now.saturating_sub(2 * span));
    let guard = state.shared.store.lock();
    let store = guard.as_ref().ok_or("The history is not available.")?;
    let side = |from: u64| {
        let mut stats = store.period_stats(from, from + span).map_err(|e| e.to_string())?;
        stats.count_reports(&reports);
        Ok::<_, String>(stats)
    };
    Ok([side(now.saturating_sub(2 * span))?, side(now.saturating_sub(span))?])
}

/// When the disk would fill or the battery wear out, where the recorded days make that clear.
#[tauri::command]
pub async fn forecasts(state: State<'_, AppState>) -> Result<Vec<Forecast>, String> {
    match state.shared.store.lock().as_ref() {
        Some(store) => store.forecasts().map_err(|e| e.to_string()),
        None => Ok(Vec::new()),
    }
}

/// Turns the report the interface put together into HTML, asks where to save it and writes it there. The path, or
/// nothing when the person cancelled.
#[tauri::command]
pub async fn export_report(app: AppHandle, report: Report) -> Result<Option<String>, String> {
    let html = report.to_html()?;
    let chosen =
        app.dialog().file().add_filter("HTML", &["html"]).set_file_name("macmetry-report.html").blocking_save_file();
    let Some(path) = chosen else { return Ok(None) };
    let path = path.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, html).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

/// Who was heaviest around one moment, by `cpu` or `memory`.
#[tauri::command]
pub fn apps_at(state: State<AppState>, ts_ms: u64, measure: String) -> Result<Vec<AppAt>, String> {
    let measure = if measure == "memory" { AppMeasure::Memory } else { AppMeasure::Cpu };
    match state.shared.store.lock().as_ref() {
        Some(store) => store.apps_at(ts_ms, measure, 3).map_err(|e| e.to_string()),
        None => Ok(Vec::new()),
    }
}

/// What keeps the Mac or its display awake now.
#[tauri::command]
pub fn keeping_awake() -> Result<Vec<KeepingAwake>, String> {
    awake::read().map_err(|e| e.to_string())
}

/// Asks where to save, then writes the file. Returns the path, or nothing when the person cancelled. The file is
/// only written after that explicit choice.
#[tauri::command]
pub async fn export_history(
    app: AppHandle,
    state: State<'_, AppState>,
    metrics: Vec<String>,
    from_ms: u64,
    to_ms: u64,
    format: String,
    include_range: bool,
) -> Result<Option<String>, String> {
    let metrics = parse_metrics(&metrics)?;
    let (extension, label) = match format.as_str() {
        "csv" => ("csv", "CSV"),
        "json" => ("json", "JSON"),
        other => return Err(format!("`{other}` is not a format. Use csv or json.")),
    };
    let series = query_all(&state, &metrics, from_ms, to_ms, 10_000)?;
    let text = if extension == "csv" {
        to_csv(&series, include_range)
    } else {
        serde_json::to_string_pretty(&to_json(&series)).map_err(|e| e.to_string())? + "\n"
    };
    let chosen = app
        .dialog()
        .file()
        .add_filter(label, &[extension])
        .set_file_name(format!("macmetry-history.{extension}"))
        .blocking_save_file();
    let Some(path) = chosen else { return Ok(None) };
    let path = path.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> Settings {
    state.shared.settings.read().clone()
}

#[tauri::command]
pub fn set_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> Result<Settings, String> {
    let settings = settings.validated()?;
    settings::save(&state.shared.settings_path, &settings).map_err(|e| format!("Could not save the settings: {e}"))?;
    state.shared.alerts.lock().set_rules(settings.alerts.clone());
    *state.shared.settings.write() = settings.clone();
    crate::window::apply_settings(&app, &settings);
    // The other windows show the same choices and have no other way to hear of them.
    let _ = app.emit("settings", &settings);
    Ok(settings)
}

/// The rules that are firing right now.
#[tauri::command]
pub fn alert_status(state: State<AppState>) -> Vec<String> {
    state.shared.alerts.lock().firing().into_iter().map(str::to_string).collect()
}

/// How long "silence" keeps a rule quiet.
const SILENCE_MS: u64 = 3_600_000;

/// The alerts that are on now and were told about, oldest first.
#[tauri::command]
pub fn active_alerts(state: State<AppState>) -> Vec<AlertPayload> {
    let firing: Vec<String> = state.shared.alerts.lock().firing().into_iter().map(str::to_string).collect();
    let mut active: Vec<AlertPayload> =
        state.shared.active.lock().values().filter(|a| firing.contains(&a.rule_id)).cloned().collect();
    active.sort_by_key(|a| a.at_ms);
    active
}

/// The names of the person's Shortcuts, to choose one for a rule.
#[tauri::command]
pub async fn list_shortcuts() -> Result<Vec<String>, String> {
    shortcuts::list()
}

/// Runs the Shortcut a saved rule names. Takes the rule, not a name, so only what was saved can run.
#[tauri::command]
pub async fn run_alert_shortcut(state: State<'_, AppState>, rule_id: String) -> Result<(), String> {
    let name = state.shared.settings.read().alerts.iter().find(|r| r.id == rule_id).and_then(|r| r.shortcut.clone());
    shortcuts::run(&name.ok_or("That rule runs no shortcut.")?)
}

/// Keeps a rule quiet for an hour.
#[tauri::command]
pub fn silence_alert(state: State<AppState>, rule_id: String) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    state.shared.alerts.lock().silence(&rule_id, now + SILENCE_MS);
    state.shared.active.lock().remove(&rule_id);
}

/// How long the router and the DNS server take to answer, when the person turned that on; `None` otherwise.
#[tauri::command]
pub async fn network_latency(state: State<'_, AppState>) -> Result<Option<Latency>, String> {
    let enabled = state.shared.settings.read().network_probe;
    Ok(state.shared.prober.lock().run(enabled, network::latency))
}

/// What each app is moving over the network now, since the last call; `None` where macOS cannot say. The first call
/// of a watch has no speeds yet.
#[tauri::command]
pub async fn network_apps(state: State<'_, AppState>) -> Result<Option<Vec<AppSpeed>>, String> {
    let Some(monitor) = state.shared.net.lock().start() else { return Ok(None) };
    let mut meter = state.shared.net_meter.lock();
    let first = meter.is_none();
    let (moved, elapsed) = meter.get_or_insert_default().read(&monitor).map_err(|e| e.to_string())?;
    let elapsed = if first { 0 } else { u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX) };
    Ok(Some(speeds(&moved, elapsed)))
}

/// The network screen closed: stop watching, unless the history needs it.
#[tauri::command]
pub fn stop_network(state: State<AppState>) {
    *state.shared.net_meter.lock() = None;
    let settings = state.shared.settings.read();
    if !(settings.record_history && settings.record_apps) {
        state.shared.net.lock().stop();
    }
}

/// The connections one app has open. They name who it talks to, so they are only read when asked and never kept.
#[tauri::command]
pub async fn network_connections(state: State<'_, AppState>, name: String) -> Result<Vec<Connection>, String> {
    // Not `start`: a reading still in flight when the screen closes must not leave the watch running.
    let Some(monitor) = state.shared.net.lock().current() else { return Ok(Vec::new()) };
    monitor.connections(&name).map_err(|e| e.to_string())
}

/// What each app moved today and this month.
#[tauri::command]
pub async fn network_usage(state: State<'_, AppState>) -> Result<NetworkUsage, String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    match state.shared.store.lock().as_ref() {
        Some(store) => store.network_usage(now, utc_offset_ms()).map_err(|e| e.to_string()),
        None => Ok(NetworkUsage::default()),
    }
}

/// How this Mac is connected.
#[tauri::command]
pub async fn network_link() -> Result<NetworkLink, String> {
    connection::read().map_err(|e| e.to_string())
}

/// What is plugged in and how full the accessories' batteries are.
#[tauri::command]
pub async fn peripherals(state: State<'_, AppState>) -> Result<Peripherals, String> {
    Ok(accessories::peripherals(&mut state.shared.usb.lock()))
}

#[tauri::command]
pub fn show_main_window(app: AppHandle) {
    crate::window::show_main(&app);
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.state::<AppState>().shared.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    app.state::<crate::disk::DiskState>().shut_down();
    app.exit(0);
}
