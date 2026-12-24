//! What the app shares between its threads: the latest reading, a short live buffer, the settings, the history
//! database and the alert engine.

use crate::engine::AlertPayload;
use crate::network::Prober;
use crate::settings::{self, Settings};
use macmetry_core::alerts::Engine;
use macmetry_core::{CoreHeat, Metric, ProcessSample, Ring, Snapshot, SystemInfo};
use macmetry_store::Store;
use macmetry_sys::net_apps::{NetMonitor, TrafficMeter};
use macmetry_sys::sampler::{Capabilities, Sampler};
use macmetry_sys::usb;
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// How many live points are kept: ten minutes at one a second.
pub const LIVE_CAPACITY: usize = 600;

/// One reading reduced to the metric values, in the order of [`Metric::ALL`]. Small enough to send hundreds at once
/// to draw the charts when the window opens.
#[derive(Debug, Clone, Serialize)]
pub struct LivePoint {
    pub ts: u64,
    pub v: Vec<Option<f64>>,
}

impl LivePoint {
    pub fn from_snapshot(snapshot: &Snapshot) -> Self {
        Self { ts: snapshot.timestamp_ms, v: Metric::ALL.iter().map(|m| m.value(snapshot)).collect() }
    }
}

/// One watch over the network for the recorder and the network screen alike.
#[derive(Default)]
pub struct NetWatch {
    monitor: Option<Arc<NetMonitor>>,
    /// This macOS cannot do it; asking again would only fail again.
    unavailable: bool,
}

impl NetWatch {
    /// The monitor if it is running. Asking through this never starts one that was stopped.
    pub fn current(&self) -> Option<Arc<NetMonitor>> {
        self.monitor.clone()
    }

    /// The monitor, started when it is not running yet.
    pub fn start(&mut self) -> Option<Arc<NetMonitor>> {
        if self.monitor.is_none() && !self.unavailable {
            match NetMonitor::new() {
                Ok(monitor) => self.monitor = Some(Arc::new(monitor)),
                Err(e) => {
                    tracing::warn!("network per app: {e}");
                    self.unavailable = true;
                }
            }
        }
        self.monitor.clone()
    }

    pub fn stop(&mut self) {
        self.monitor = None;
    }
}

pub struct Shared {
    pub system: SystemInfo,
    pub capabilities: Capabilities,
    pub latest: RwLock<Option<Snapshot>>,
    /// The last processes read; most snapshots carry none.
    pub processes: Mutex<Vec<ProcessSample>>,
    pub live: Mutex<Ring<LivePoint>>,
    pub heat: Mutex<CoreHeat>,
    pub settings: RwLock<Settings>,
    pub settings_path: PathBuf,
    pub store: Mutex<Option<Store>>,
    pub alerts: Mutex<Engine>,
    /// The alerts that fired and have not resolved, by rule.
    pub active: Mutex<HashMap<String, AlertPayload>>,
    /// Watches what each app moves over the network, while something needs it.
    pub net: Mutex<NetWatch>,
    /// The network screen's own meter, so what it shows does not disturb what is recorded.
    pub net_meter: Mutex<Option<TrafficMeter>>,
    pub prober: Mutex<Prober>,
    pub usb: Mutex<usb::Reader>,
    pub stop: AtomicBool,
    /// Set while a screen that lists every process is open.
    pub all_processes: AtomicBool,
}

pub struct AppState {
    pub shared: Arc<Shared>,
}

impl AppState {
    /// Starts the collectors (which takes a moment) and opens the settings and the history. The sampler is returned
    /// separately because the sampling thread owns it.
    pub fn new() -> (Self, Sampler) {
        let sampler = Sampler::new();
        let data_dir = macmetry_store::data_dir();
        let settings_path = data_dir.join("settings.json");
        let loaded = settings::load(&settings_path);
        let store = match Store::open_default() {
            Ok(store) => Some(store),
            Err(e) => {
                tracing::warn!("The history is unavailable: {e}");
                None
            }
        };
        let shared = Arc::new(Shared {
            system: sampler.system().clone(),
            capabilities: sampler.capabilities(),
            latest: RwLock::new(None),
            processes: Mutex::new(Vec::new()),
            live: Mutex::new(Ring::new(LIVE_CAPACITY)),
            heat: Mutex::new(CoreHeat::default()),
            alerts: Mutex::new(Engine::new(loaded.alerts.clone())),
            active: Mutex::new(HashMap::new()),
            settings: RwLock::new(loaded),
            settings_path,
            store: Mutex::new(store),
            net: Mutex::new(NetWatch::default()),
            net_meter: Mutex::new(None),
            prober: Mutex::new(Prober::default()),
            usb: Mutex::default(),
            stop: AtomicBool::new(false),
            all_processes: AtomicBool::new(false),
        });
        (Self { shared }, sampler)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use macmetry_core::CpuUsage;

    #[test]
    fn a_live_point_follows_the_metric_order() {
        let snapshot = Snapshot {
            timestamp_ms: 7,
            cpu: Some(CpuUsage { total_pct: 42.0, ..Default::default() }),
            ..Default::default()
        };
        let point = LivePoint::from_snapshot(&snapshot);
        assert_eq!(point.ts, 7);
        assert_eq!(point.v.len(), Metric::ALL.len());
        let at = Metric::ALL.iter().position(|m| *m == Metric::CpuTotal).unwrap();
        assert_eq!(point.v[at], Some(42.0));
        let battery = Metric::ALL.iter().position(|m| *m == Metric::BatteryPercent).unwrap();
        assert_eq!(point.v[battery], None, "a missing part is null, not zero");
    }
}
