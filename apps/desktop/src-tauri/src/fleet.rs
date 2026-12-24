//! *My Macs*: the service that answers paired Macs, the search for them and what each last said. Nothing of it exists
//! while the setting is off.

use crate::settings::Settings;
use crate::state::{AppState, Shared};
use macmetry_core::Metric;
use macmetry_fleet::{DriveState, PORT, Pairing, Registry, Report, Service, reports_csv};
use macmetry_sys::bonjour::{self, Announcement, Found};
use macmetry_sys::system::utc_offset_ms;
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// How often the paired Macs are looked for and asked.
const EVERY: Duration = Duration::from_secs(10);
const SEARCH: Duration = Duration::from_secs(2);
const DAY_MS: i64 = 86_400_000;

#[derive(Default)]
struct Seen {
    found: Vec<Found>,
    /// By key: what it last said and when, by this Mac's clock.
    reports: HashMap<String, (Report, u64)>,
}

struct Running {
    service: Arc<Service>,
    /// Held so the announcement lasts.
    _announcement: Option<Announcement>,
    name: String,
    stop: Arc<AtomicBool>,
    seen: Arc<Mutex<Seen>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The search thread may still hold the service; the port closes now.
        self.service.stop();
    }
}

#[derive(Default)]
struct Inner {
    running: Option<Running>,
    error: Option<String>,
}

#[derive(Default)]
pub struct FleetState(Mutex<Inner>);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The totals a paired Mac is told.
fn report(shared: &Shared, name: &str) -> Report {
    let snapshot = shared.latest.read().clone();
    let value = |metric: Metric| snapshot.as_ref().and_then(|s| metric.value(s));
    let offset = utc_offset_ms();
    let local = i64::try_from(now_ms()).unwrap_or(0) + offset;
    let midnight = u64::try_from(local - local.rem_euclid(DAY_MS) - offset).unwrap_or(0);
    let energy = shared
        .store
        .lock()
        .as_ref()
        .and_then(|store| store.daily_energy(midnight, offset).ok())
        .and_then(|days| days.last().map(|day| day.kwh));
    let drive = snapshot.as_ref().and_then(|s| s.drive_health.as_ref()).map(|d| {
        if d.failing > 0 {
            DriveState::Replace
        } else if d.worst_used_pct.is_some_and(|v| v >= 90) || d.lowest_spare_pct.is_some_and(|v| v <= 10) {
            DriveState::Attention
        } else {
            DriveState::Good
        }
    });
    Report {
        name: name.to_string(),
        chip: shared.system.chip.clone(),
        macos: shared.system.os_version.clone(),
        cpu_pct: value(Metric::CpuTotal),
        memory_pct: value(Metric::MemoryUsedPct),
        disk_used_pct: value(Metric::DiskFreePct).map(|free| 100.0 - free),
        temperature_c: value(Metric::TempCpu).or_else(|| value(Metric::TempMax)),
        energy_today_kwh: energy,
        drive,
        alerts: u32::try_from(shared.alerts.lock().firing().len()).unwrap_or(u32::MAX),
    }
}

fn start(shared: Arc<Shared>, name: String) -> Result<Running, String> {
    let path = shared.settings_path.with_file_name("fleet.json");
    let registry = Registry::open(&path).map_err(|e| e.to_string())?;
    let (told, called) = (shared.clone(), name.clone());
    let service = Service::start(registry, &name, PORT, move || report(&told, &called)).map_err(|e| e.to_string())?;
    let service = Arc::new(service);
    let announcement = bonjour::announce(&name, service.port(), &service.id());
    let (stop, seen) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Seen::default())));
    let (watched, stopped, heard) = (service.clone(), stop.clone(), seen.clone());
    std::thread::Builder::new()
        .name("macmetry-fleet-search".into())
        .spawn(move || search(&watched, &stopped, &heard))
        .map_err(|e| e.to_string())?;
    Ok(Running { service, _announcement: announcement, name, stop, seen })
}

/// Looks for the paired Macs and asks each how it is, until stopped.
fn search(service: &Service, stop: &AtomicBool, seen: &Mutex<Seen>) {
    while !stop.load(Ordering::SeqCst) {
        let own = service.id();
        let found: Vec<Found> = bonjour::find(SEARCH).into_iter().filter(|f| f.id != own).collect();
        seen.lock().found.clone_from(&found);
        for peer in service.peers() {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            // Where it announces itself now, then where it was last reached: anyone can announce anything, so a false
            // announcement must not hide the true address.
            let announced =
                found.iter().filter(|f| peer.key.starts_with(&f.id)).map(|f| format!("{}:{}", f.host, f.port));
            let addresses: Vec<String> = announced.take(3).chain(peer.address.clone()).collect();
            if let Some(report) = addresses.iter().find_map(|a| service.fetch(&peer.key, a).ok()) {
                seen.lock().reports.insert(peer.key.clone(), (report, now_ms()));
            }
        }
        let until = Instant::now() + EVERY;
        while Instant::now() < until && !stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

/// Starts, renames or stops the service to match the settings.
pub fn apply(app: &AppHandle, settings: &Settings) {
    let shared = app.state::<AppState>().shared.clone();
    let state = app.state::<FleetState>();
    let mut inner = state.0.lock();
    if !settings.fleet_enabled {
        inner.running = None;
        inner.error = None;
        return;
    }
    let name = if settings.fleet_name.is_empty() { shared.system.model.clone() } else { settings.fleet_name.clone() };
    if inner.running.as_ref().is_some_and(|r| r.name == name) {
        return;
    }
    // The old one goes first, to free its port.
    inner.running = None;
    match start(shared, name) {
        Ok(running) => {
            inner.running = Some(running);
            inner.error = None;
        }
        Err(e) => {
            tracing::warn!("Could not start My Macs: {e}");
            inner.error = Some(e);
        }
    }
}

#[derive(Serialize)]
pub struct PeerView {
    key: String,
    name: String,
    report: Option<Report>,
    /// When it last answered, by this Mac's clock.
    seen_ms: Option<u64>,
}

#[derive(Serialize)]
pub struct FoundView {
    name: String,
    address: String,
}

#[derive(Serialize)]
pub struct Status {
    enabled: bool,
    error: Option<String>,
    /// Where another Mac can reach this one by hand.
    address: Option<String>,
    this: Option<Report>,
    peers: Vec<PeerView>,
    /// Macs on the network that are not paired yet.
    found: Vec<FoundView>,
    pairing: Pairing,
}

/// Runs something on the service, which only exists while the setting is on.
fn with<T>(state: &State<FleetState>, act: impl FnOnce(&Running) -> T) -> Result<T, String> {
    state.0.lock().running.as_ref().map(act).ok_or_else(|| "My Macs is turned off.".to_string())
}

#[tauri::command]
pub fn fleet_status(app: State<AppState>, state: State<FleetState>) -> Status {
    let inner = state.0.lock();
    let Some(running) = inner.running.as_ref() else {
        return Status {
            enabled: false,
            error: inner.error.clone(),
            address: None,
            this: None,
            peers: Vec::new(),
            found: Vec::new(),
            pairing: Pairing::Closed,
        };
    };
    let seen = running.seen.lock();
    let paired = running.service.peers();
    let peers = paired
        .iter()
        .map(|p| {
            let heard = seen.reports.get(&p.key);
            PeerView {
                key: p.key.clone(),
                name: p.name.clone(),
                report: heard.map(|h| h.0.clone()),
                seen_ms: heard.map(|h| h.1),
            }
        })
        .collect();
    let found = seen
        .found
        .iter()
        .filter(|f| !paired.iter().any(|p| p.key.starts_with(&f.id)))
        .map(|f| FoundView { name: macmetry_fleet::clean_name(&f.name), address: format!("{}:{}", f.host, f.port) })
        .collect();
    Status {
        enabled: true,
        error: None,
        address: bonjour::host_name().map(|h| format!("{h}:{}", running.service.port())),
        this: Some(report(&app.shared, &running.name)),
        peers,
        found,
        pairing: running.service.pairing(),
    }
}

#[tauri::command]
pub fn fleet_pair_open(state: State<FleetState>) -> Result<(), String> {
    with(&state, |r| r.service.open_pairing())
}

#[tauri::command]
pub fn fleet_pair_with(state: State<FleetState>, address: String) -> Result<(), String> {
    let address = address.trim();
    // A host and a port, nothing else.
    let ok = address.len() <= 300
        && address.rsplit_once(':').is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok());
    if !ok {
        return Err("Write the address as name:port.".to_string());
    }
    with(&state, |r| r.service.pair_with(address))
}

#[tauri::command]
pub fn fleet_pair_decide(state: State<FleetState>, accept: bool) -> Result<(), String> {
    with(&state, |r| r.service.decide(accept))
}

#[tauri::command]
pub fn fleet_pair_close(state: State<FleetState>) -> Result<(), String> {
    with(&state, |r| r.service.close_pairing())
}

/// Writes this Mac's report and those of the paired ones, where the person chooses. `key` keeps one paired Mac only.
#[tauri::command]
pub async fn fleet_export(app: AppHandle, format: String, key: Option<String>) -> Result<Option<String>, String> {
    let (extension, label) = match format.as_str() {
        "csv" => ("csv", "CSV"),
        "json" => ("json", "JSON"),
        other => return Err(format!("`{other}` is not a format. Use csv or json.")),
    };
    let reports: Vec<Report> = {
        let state = app.state::<FleetState>();
        let inner = state.0.lock();
        let running = inner.running.as_ref().ok_or("My Macs is turned off.")?;
        let heard = running.seen.lock();
        let own = key.is_none().then(|| report(&app.state::<AppState>().shared, &running.name));
        let others = running.service.peers().into_iter().filter(|p| key.as_ref().is_none_or(|k| *k == p.key));
        own.into_iter().chain(others.filter_map(|p| heard.reports.get(&p.key).map(|h| h.0.clone()))).collect()
    };
    let text = if extension == "csv" {
        reports_csv(&reports)
    } else {
        serde_json::to_string_pretty(&reports).map_err(|e| e.to_string())? + "\n"
    };
    let chosen = app
        .dialog()
        .file()
        .add_filter(label, &[extension])
        .set_file_name(format!("macmetry-macs.{extension}"))
        .blocking_save_file();
    let Some(path) = chosen else { return Ok(None) };
    let path = path.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub fn fleet_unpair(state: State<FleetState>, key: String) -> Result<(), String> {
    with(&state, |r| {
        r.seen.lock().reports.remove(&key);
        r.service.unpair(&key)
    })?
    .map_err(|e| e.to_string())
}
