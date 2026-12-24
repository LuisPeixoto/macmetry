//! The sampling thread: measures every interval, keeps the live buffer, records the history, checks the alerts, tells
//! the windows and updates the menu bar title.

use crate::menu_image::{self, CHART_ITEMS, Segment};
use crate::shortcuts;
use crate::signals;
use crate::state::{LivePoint, Shared};
use crate::title::{menu_bar_parts, menu_bar_title};
use crate::tray::{self, Readings};
use macmetry_core::alerts::{EventKind, Rule, culprit};
use macmetry_core::apps::AppReading;
use macmetry_core::{AppGroup, Snapshot};
use macmetry_core::{Happening, HappeningKind, Watcher};
use macmetry_sys::net_apps::TrafficRecorder;
use macmetry_sys::process::AppRecorder;
use macmetry_sys::sampler::{SampleOptions, Sampler};
use macmetry_sys::system::utc_offset_ms;
use serde::Serialize;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

/// How often the history is tidied (aggregated and pruned).
const MAINTENANCE_MS: u64 = 60_000;

/// How often the signals for the alert rules are worked out.
const SIGNALS_MS: u64 = 60_000;

/// What each app used in the last minute, shaped like the groups of the live list.
fn as_groups(readings: &[AppReading]) -> Vec<AppGroup> {
    readings
        .iter()
        .map(|r| AppGroup {
            name: r.name.clone(),
            cpu_pct: r.cpu_pct,
            memory_bytes: r.memory_bytes,
            disk_read_bps: r.read_bytes as f64 / 60.0,
            disk_write_bps: r.written_bytes as f64 / 60.0,
            ..Default::default()
        })
        .collect()
}

/// What the interface hears when an alert fires or clears.
#[derive(Debug, Clone, Serialize)]
pub struct AlertPayload {
    pub rule_id: String,
    pub name: String,
    pub kind: &'static str,
    pub message: String,
    pub value: f64,
    pub at_ms: u64,
    /// The app behind it, when one can be named.
    pub app: Option<String>,
}

/// The text of a notification: what happened and, when known, who was behind it.
fn notice(alert: &AlertPayload) -> String {
    match &alert.app {
        Some(app) => format!("{} \u{2014} {app}", alert.message),
        None => alert.message.clone(),
    }
}

/// Plain text, unless one of the readings on show has a chart chosen for it.
fn readings(snapshot: &Snapshot, items: &[String], charts: &[String], history: &[LivePoint]) -> Readings {
    let parts = menu_bar_parts(snapshot, items);
    let charted = |item: &str| CHART_ITEMS.contains(&item) && charts.iter().any(|c| c == item);
    let title = menu_bar_title(&parts);
    if title.is_empty() {
        return Readings::Nothing;
    }
    if !parts.iter().any(|(item, _)| charted(item)) {
        return Readings::Text(title);
    }
    let segments = parts
        .into_iter()
        .map(|(item, text)| Segment { text, bars: charted(item).then(|| menu_image::bars(item, history)) })
        .collect();
    Readings::Picture { segments, spoken: title }
}

fn any_window_visible(app: &AppHandle) -> bool {
    app.webview_windows().values().any(|w| w.is_visible().unwrap_or(false))
}

pub fn spawn(app: AppHandle, shared: Arc<Shared>, mut sampler: Sampler) {
    let spawned = std::thread::Builder::new().name("macmetry-sampler".into()).spawn(move || {
        let (mut tick, mut last_maintenance) = (0u64, 0u64);
        let mut shown = Readings::default();
        // Present only while apps are being recorded, so turning it off stops reading them for this.
        let mut apps: Option<AppRecorder> = None;
        let mut traffic: Option<TrafficRecorder> = None;
        let mut watcher = Watcher::default();
        let mut booted = false;
        // What each app used in the last minute it was read, and what was worked out from the history.
        let mut last_apps: Vec<AppGroup> = Vec::new();
        let (mut signals, mut last_signals) = (None, 0u64);
        let mut next = Instant::now() + Duration::from_millis(u64::from(shared.settings.read().interval_ms));
        while !shared.stop.load(Ordering::Relaxed) {
            // Wait in short steps so quitting is never held up by a long interval.
            while Instant::now() < next {
                if shared.stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep((next - Instant::now()).min(Duration::from_millis(50)));
            }
            let (interval, record, record_apps, menu_bar, items, charts, notifications) = {
                let s = shared.settings.read();
                (
                    s.interval_ms,
                    s.record_history,
                    s.record_history && s.record_apps,
                    s.menu_bar_enabled,
                    s.menu_bar_items.clone(),
                    s.menu_bar_charts.clone(),
                    s.notifications,
                )
            };
            let visible = any_window_visible(&app);
            // Processes cost the most to read, so they are read every other tick, and only when someone can see them.
            let mut snapshot = sampler.sample(SampleOptions {
                processes: visible && tick.is_multiple_of(2),
                all_processes: shared.all_processes.load(Ordering::Relaxed),
                ..Default::default()
            });
            tick += 1;
            if snapshot.timestamp_ms.saturating_sub(last_signals) >= SIGNALS_MS {
                last_signals = snapshot.timestamp_ms;
                let rules: Vec<Rule> = shared.alerts.lock().rules().to_vec();
                let store = shared.store.lock();
                signals = Some(signals::work_out(&rules, store.as_ref(), &snapshot, &last_apps));
            }
            snapshot.signals.clone_from(&signals);

            shared.live.lock().push(LivePoint::from_snapshot(&snapshot));
            if let Some(cpu) = &snapshot.cpu {
                shared.heat.lock().push(snapshot.timestamp_ms, cpu.cores.iter().map(|c| c.usage_pct));
            }
            if !snapshot.processes.is_empty() {
                shared.processes.lock().clone_from(&snapshot.processes);
            }
            *shared.latest.write() = Some(snapshot.clone());

            let happened = watcher.observe(&snapshot);
            if record && let Some(store) = shared.store.lock().as_ref() {
                // Before the first reading is stored, which would otherwise be newer than the restart.
                if !booted {
                    booted = true;
                    if let Err(e) = store.note_boot(sampler.system().boot_time_ms) {
                        tracing::warn!("Could not note the restart: {e}");
                    }
                }
                for event in &happened {
                    if let Err(e) = store.record_event(event) {
                        tracing::warn!("Could not record an event: {e}");
                    }
                }
                if let Err(e) = store.record(&snapshot) {
                    tracing::warn!("Could not record: {e}");
                }
                if snapshot.timestamp_ms.saturating_sub(last_maintenance) >= MAINTENANCE_MS {
                    last_maintenance = snapshot.timestamp_ms;
                    if let Err(e) = store.record_drives(snapshot.timestamp_ms, sampler.drives()) {
                        tracing::warn!("Could not record the drives' health: {e}");
                    }
                    if let Some(battery) = &snapshot.battery
                        && let Err(e) = store.record_battery(snapshot.timestamp_ms, battery)
                    {
                        tracing::warn!("Could not record the battery's health: {e}");
                    }
                    if let Err(e) = store.maintain(snapshot.timestamp_ms) {
                        tracing::warn!("Could not tidy the history: {e}");
                    }
                }
            }

            if record_apps {
                let recorder = apps.get_or_insert_with(AppRecorder::new);
                if let Some(busiest) = recorder.due() {
                    last_apps = as_groups(&busiest);
                    if let Some(store) = shared.store.lock().as_ref()
                        && let Err(e) = store.record_apps(snapshot.timestamp_ms, &busiest)
                    {
                        tracing::warn!("Could not record the apps: {e}");
                    }
                }
                if traffic.is_none() {
                    traffic = shared.net.lock().start().map(TrafficRecorder::new);
                }
                if let Some(moved) = traffic.as_mut().and_then(TrafficRecorder::due)
                    && let Some(store) = shared.store.lock().as_ref()
                    && let Err(e) = store.record_network(snapshot.timestamp_ms, utc_offset_ms(), &moved)
                {
                    tracing::warn!("Could not record the network use: {e}");
                }
            } else {
                if traffic.take().is_some() {
                    shared.net.lock().stop();
                }
                apps = None;
                last_apps.clear();
            }

            let events = shared.alerts.lock().evaluate(&snapshot);
            for event in events {
                let rules: Vec<Rule> = shared.alerts.lock().rules().to_vec();
                let Some(rule) = rules.iter().find(|r| r.id == event.rule_id) else { continue };
                let payload = AlertPayload {
                    rule_id: rule.id.clone(),
                    name: rule.name.clone(),
                    kind: if event.kind == EventKind::Fired { "fired" } else { "resolved" },
                    message: rule.message(event.value),
                    value: event.value,
                    at_ms: event.at_ms,
                    app: (event.kind == EventKind::Fired)
                        .then(|| culprit(rule.metric, &last_apps, signals.as_ref()))
                        .flatten(),
                };
                if event.kind == EventKind::Fired {
                    shared.active.lock().insert(payload.rule_id.clone(), payload.clone());
                } else {
                    shared.active.lock().remove(&payload.rule_id);
                }
                let _ = app.emit("alert", &payload);
                if record && let Some(store) = shared.store.lock().as_ref() {
                    let kind = if event.kind == EventKind::Fired {
                        HappeningKind::AlertFired
                    } else {
                        HappeningKind::AlertResolved
                    };
                    let happening = Happening {
                        subject: Some(event.rule_id.clone()),
                        app: payload.app.clone(),
                        value: Some(event.value),
                        ..Happening::new(event.at_ms, kind)
                    };
                    if let Err(e) = store.record_event(&happening) {
                        tracing::warn!("Could not record an event: {e}");
                    }
                }
                if event.kind == EventKind::Fired
                    && let Some(name) = rule.shortcut.clone()
                {
                    // On its own thread: a shortcut may take a while and the sampler must not.
                    std::thread::spawn(move || {
                        if let Err(e) = shortcuts::run(&name) {
                            tracing::warn!("Could not run the shortcut: {e}");
                        }
                    });
                }
                if notifications && event.kind == EventKind::Fired {
                    let shown = app.notification().builder().title(&rule.name).body(notice(&payload)).show();
                    if let Err(e) = shown {
                        tracing::warn!("Could not show a notification: {e}");
                    }
                }
            }

            if visible {
                let _ = app.emit("snapshot", &snapshot);
            }
            let next_readings = if !menu_bar {
                Readings::Nothing
            } else {
                let history: Vec<LivePoint> = if charts.is_empty() {
                    Vec::new()
                } else {
                    let live = shared.live.lock();
                    let mut latest: Vec<LivePoint> = live.iter().rev().take(menu_image::BARS).cloned().collect();
                    latest.reverse();
                    latest
                };
                readings(&snapshot, &items, &charts, &history)
            };
            tray::show_readings(&app, &mut shown, next_readings);
            next += Duration::from_millis(u64::from(interval));
            // After a long pause (sleep, a stalled disk) do not try to catch up with a burst of readings.
            next = next.max(Instant::now());
        }
    });
    if let Err(e) = spawned {
        tracing::error!("Could not start the sampler: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use macmetry_core::CpuUsage;

    fn one(item: &str) -> Vec<String> {
        vec![item.to_string()]
    }

    #[test]
    fn a_picture_only_when_a_reading_on_show_has_a_chart() {
        let cpu = Snapshot { cpu: Some(CpuUsage { total_pct: 5.0, ..Default::default() }), ..Default::default() };
        assert_eq!(readings(&cpu, &one("cpu"), &[], &[]), Readings::Text("CPU 5%".into()));
        assert_eq!(readings(&cpu, &one("cpu"), &one("memory"), &[]), Readings::Text("CPU 5%".into()));
        assert!(matches!(readings(&cpu, &one("cpu"), &one("cpu"), &[]), Readings::Picture { .. }));
        assert_eq!(readings(&Snapshot::default(), &one("cpu"), &one("cpu"), &[]), Readings::Nothing);
    }
}
