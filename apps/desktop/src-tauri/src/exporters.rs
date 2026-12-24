//! Handing the readings to monitoring systems: the Prometheus page and the OpenTelemetry sender. Each exists only
//! while its setting is on.

use crate::settings::Settings;
use crate::state::{AppState, Shared};
use macmetry_core::exposition::{Machine, otlp, prometheus};
use macmetry_fleet::{Listen, MetricsServer, PROMETHEUS_PORT, Secrets, otlp_send};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};

/// How often the readings are sent to the collector.
const EVERY: Duration = Duration::from_secs(60);
const FIRST: Duration = Duration::from_secs(5);

#[derive(Default, Clone)]
struct Sent {
    at_ms: Option<u64>,
    error: Option<String>,
}

struct Sender {
    stop: Arc<AtomicBool>,
    address: String,
    sent: Arc<Mutex<Sent>>,
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct Inner {
    /// With whether it was opened to the network.
    page: Option<(MetricsServer, bool)>,
    page_error: Option<String>,
    sender: Option<Sender>,
}

#[derive(Default)]
pub struct ExportersState(Mutex<Inner>);

fn secrets_path(shared: &Shared) -> PathBuf {
    shared.settings_path.with_file_name("exporters.json")
}

fn machine(shared: &Shared) -> Machine {
    let name = shared.settings.read().fleet_name.clone();
    Machine {
        name: if name.is_empty() { shared.system.model.clone() } else { name },
        model: shared.system.model.clone(),
        os_version: shared.system.os_version.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

fn start_page(shared: &Arc<Shared>, network: bool) -> Result<MetricsServer, String> {
    // The token is made only when the page leaves this Mac.
    let token =
        if network { Some(Secrets::open(&secrets_path(shared)).token().map_err(|e| e.to_string())?) } else { None };
    let told = shared.clone();
    MetricsServer::start(Listen { port: PROMETHEUS_PORT, network, token }, move || {
        let latest = told.latest.read().clone();
        prometheus(&machine(&told), latest.as_ref())
    })
    .map_err(|e| e.to_string())
}

fn start_sender(shared: &Arc<Shared>, address: String) -> Sender {
    let (stop, sent) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Sent::default())));
    let (shared, stopped, told, to) = (shared.clone(), stop.clone(), sent.clone(), address.clone());
    let spawned = std::thread::Builder::new().name("macmetry-otlp".into()).spawn(move || {
        let mut next = Instant::now() + FIRST;
        while !stopped.load(Ordering::SeqCst) {
            if Instant::now() < next {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            next = Instant::now() + EVERY;
            let Some(snapshot) = shared.latest.read().clone() else { continue };
            let secrets = Secrets::open(&secrets_path(&shared));
            let body = otlp(&machine(&shared), &snapshot).to_string();
            let result = otlp_send(&to, secrets.header(&to), body.as_bytes());
            let mut told = told.lock();
            match result {
                Ok(()) => {
                    told.at_ms = SystemTime::now().duration_since(UNIX_EPOCH).ok().map(|d| d.as_millis() as u64);
                    told.error = None;
                }
                Err(e) => told.error = Some(e.to_string()),
            }
        }
    });
    if let Err(e) = spawned {
        sent.lock().error = Some(e.to_string());
    }
    Sender { stop, address, sent }
}

/// Starts, restarts or stops each exporter to match the settings.
pub fn apply(app: &AppHandle, settings: &Settings) {
    let shared = app.state::<AppState>().shared.clone();
    let state = app.state::<ExportersState>();
    let mut inner = state.0.lock();

    if !settings.prometheus_enabled {
        inner.page = None;
        inner.page_error = None;
    } else if inner.page.as_ref().is_none_or(|(_, network)| *network != settings.prometheus_network) {
        // The old one goes first, to free the port; it closes within a moment of being dropped.
        if inner.page.take().is_some() {
            std::thread::sleep(Duration::from_millis(120));
        }
        match start_page(&shared, settings.prometheus_network) {
            Ok(server) => {
                inner.page = Some((server, settings.prometheus_network));
                inner.page_error = None;
            }
            Err(e) => {
                tracing::warn!("Could not serve the metrics: {e}");
                inner.page_error = Some(e);
            }
        }
    }

    if !settings.otlp_enabled {
        inner.sender = None;
    } else if inner.sender.as_ref().is_none_or(|s| s.address != settings.otlp_endpoint) {
        inner.sender = Some(start_sender(&shared, settings.otlp_endpoint.clone()));
    }
}

#[derive(Serialize)]
pub struct Status {
    port: Option<u16>,
    page_error: Option<String>,
    /// What Prometheus must show, when the page is open to the network.
    token: Option<String>,
    header_set: bool,
    sent_ms: Option<u64>,
    send_error: Option<String>,
}

#[tauri::command]
pub fn exporters_status(app: State<AppState>, state: State<ExportersState>) -> Status {
    let mut secrets = Secrets::open(&secrets_path(&app.shared));
    let inner = state.0.lock();
    let network = inner.page.as_ref().is_some_and(|(_, network)| *network);
    let sent = inner.sender.as_ref().map(|s| s.sent.lock().clone()).unwrap_or_default();
    Status {
        port: inner.page.as_ref().map(|(server, _)| server.port()),
        page_error: inner.page_error.clone(),
        token: if network { secrets.token().ok() } else { None },
        header_set: secrets.header(&app.shared.settings.read().otlp_endpoint).is_some(),
        sent_ms: sent.at_ms,
        send_error: sent.error,
    }
}

/// Keeps or, with none, forgets the header for the collector at `address`. It is never read back, and another
/// collector never gets it.
#[tauri::command]
pub fn exporters_set_header(app: State<AppState>, header: Option<String>, address: String) -> Result<(), String> {
    Secrets::open(&secrets_path(&app.shared)).set_header(header.as_deref(), &address).map_err(|e| e.to_string())
}
