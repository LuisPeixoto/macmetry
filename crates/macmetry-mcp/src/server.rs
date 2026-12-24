//! The tools. Each one is a thin wrapper over the same collectors, history and formatting the app and the command
//! line use, so a number means the same thing everywhere. Every tool only reads.

use crate::args;
use crate::disk::DiskAccess;
use crate::privacy::{for_assistant, link_for_assistant, without_paths};
use crate::watch::{DEFAULT_KEPT, MAX_KEPT, WatchHub};
use macmetry_core::alerts::format_value;
use macmetry_core::health::lifetime;
use macmetry_core::series::civil_from_days;
use macmetry_core::timespec::parse_duration;
use macmetry_core::{Metric, ProcessSort, Snapshot, group_by_app, top};
use macmetry_store::{MAX_REPORT_DAYS, Store, diagnose_now, energy_price};
use macmetry_sys::process::ProcessCollector;
use macmetry_sys::sampler::{Capabilities, SampleOptions, Sampler};
use macmetry_sys::system::utc_offset_ms;
use macmetry_sys::{accessories, connection, net_apps, usb};
use macmetry_sys::{awake, battery, reports, system};
use parking_lot::Mutex;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, GetPromptRequestParams, GetPromptResponse, InitializeResult, ListPromptsResult,
    ListResourceTemplatesResult, ListResourcesResult, PaginatedRequestParams, ReadResourceRequestParams,
    ReadResourceResponse, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler, tool, tool_handler, tool_router};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The longest text a tool returns. Assistants read what is sent, so keep it focused.
pub(crate) const MAX_TEXT: usize = 60_000;
const MAX_WAIT_MS: u64 = 5_000;
const MIN_WAIT_MS: u64 = 200;
const MAX_PROCESSES: usize = 100;

/// The parts of a snapshot that `sections` can pick.
pub(crate) const SECTIONS: [&str; 10] =
    ["cpu", "memory", "disks", "network", "gpus", "sensors", "power", "battery", "thermal", "processes"];

struct Processes {
    collector: ProcessCollector,
    last: Instant,
}

#[derive(Clone)]
pub struct MacmetryServer {
    sampler: Arc<Mutex<Option<Sampler>>>,
    processes: Arc<Mutex<Option<Processes>>>,
    watches: Arc<WatchHub>,
    history: PathBuf,
    pub(crate) disk: Option<Arc<DiskAccess>>,
    tool_router: ToolRouter<MacmetryServer>,
}

pub(crate) fn json<T: Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string_pretty(value).map(|t| cap(t, MAX_TEXT)).map_err(|e| e.to_string())
}

/// Cuts text that is too long, and says so. Used for what is already text; structured results are bounded by items
/// before they are serialized, so they are never cut in the middle of JSON.
pub(crate) fn cap(mut text: String, max: usize) -> String {
    if text.len() > max {
        let mut end = max;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n… (cut: ask for fewer sections or points)");
    }
    text
}

fn reply(result: Result<String, String>) -> CallToolResult {
    match result {
        Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
        Err(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
    }
}

/// Keeps only the named parts of a snapshot. An unknown name is an error that lists the valid ones.
pub(crate) fn pick_sections(mut snapshot: Snapshot, sections: &[String]) -> Result<Snapshot, String> {
    if let Some(bad) = sections.iter().find(|s| !SECTIONS.contains(&s.as_str())) {
        return Err(format!("`{bad}` is not a section. Choose from: {}.", SECTIONS.join(", ")));
    }
    let wants = |name: &str| sections.iter().any(|s| s == name);
    if !wants("cpu") {
        snapshot.cpu = None;
    }
    if !wants("memory") {
        snapshot.memory = None;
    }
    if !wants("disks") {
        snapshot.disks = None;
        snapshot.drive_health = None;
    }
    if !wants("network") {
        snapshot.network = None;
    }
    if !wants("gpus") {
        snapshot.gpus.clear();
    }
    if !wants("sensors") {
        snapshot.sensors = None;
    }
    if !wants("power") {
        snapshot.power = None;
    }
    if !wants("battery") {
        snapshot.battery = None;
    }
    if !wants("thermal") {
        snapshot.thermal_pressure = None;
    }
    if !wants("processes") {
        snapshot.processes.clear();
    }
    Ok(snapshot)
}

/// Enough to take in every process a Mac runs.
const EVERY_PROCESS: usize = 5_000;
/// The history keeps a month.
const MAX_TIMELINE_MS: u64 = 30 * 86_400_000;
const MAX_HAPPENINGS: usize = 300;

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn parse_metrics(keys: &[String]) -> Result<Vec<Metric>, String> {
    keys.iter()
        .map(|key| {
            Metric::from_key(key).ok_or_else(|| {
                format!("`{key}` is not a metric. list_metrics shows them all (for example cpu.total, temp.max).")
            })
        })
        .collect()
}

/// Who is using the network, without anything that says with whom.
fn network_report(history: &std::path::Path) -> Result<String, String> {
    let link = connection::read().map_err(|e| e.to_string())?;
    let apps_now = net_apps::sample(Duration::from_secs(1));
    let recorded = Store::open_read_only(history)
        .ok()
        .and_then(|s| s.network_usage(now_ms(), utc_offset_ms()).ok())
        .map(|usage| {
            let since = usage.since_day.map(|day| {
                let (year, month, day) = civil_from_days(i64::from(day));
                format!("{year:04}-{month:02}-{day:02}")
            });
            serde_json::json!({ "since": since, "apps": usage.apps })
        });
    json(&serde_json::json!({ "connection": link_for_assistant(&link), "apps_now": apps_now, "recorded": recorded }))
}

/// The health of every drive, without what could identify the hardware.
fn drive_report(history: &std::path::Path) -> Result<String, String> {
    let drives = macmetry_sys::smart::health().map_err(|e| e.to_string())?;
    // No history yet only means there is no estimate.
    let store = Store::open_read_only(history).ok();
    let report: Vec<serde_json::Value> = drives
        .iter()
        .map(|d| {
            let days = store.as_ref().and_then(|s| s.drive_history(&d.id).ok()).unwrap_or_default();
            let mut value = serde_json::to_value(d).map_err(|e| e.to_string())?;
            if let Some(fields) = value.as_object_mut() {
                fields.remove("id");
                fields.remove("attributes");
                fields.insert("lifetime".into(), serde_json::json!(lifetime(&days)));
            }
            Ok(value)
        })
        .collect::<Result<_, String>>()?;
    json(&report)
}

impl MacmetryServer {
    /// A server that reads the history at `history`.
    pub fn new(history: PathBuf) -> Self {
        let tool_router = Self::metrics_router() + Self::history_router() + Self::why_router() + Self::watches_router();
        Self {
            sampler: Arc::new(Mutex::new(None)),
            processes: Arc::new(Mutex::new(None)),
            watches: WatchHub::new(),
            history,
            disk: None,
            tool_router,
        }
    }

    /// Adds the disk tools, which answer with file paths. `scans` is the database of earlier analyses.
    #[must_use]
    pub fn with_disk(mut self, scans: PathBuf) -> Self {
        self.disk = Some(Arc::new(DiskAccess::new(scans)));
        self.tool_router += Self::disk_router();
        self
    }

    /// The disk tools, which are offered only when allowed.
    pub fn disk_tool_definitions() -> Vec<rmcp::model::Tool> {
        Self::disk_router().list_all()
    }

    /// The tools this server offers by default, without starting any collector. Used to generate the reference.
    pub fn tool_definitions() -> Vec<rmcp::model::Tool> {
        (Self::metrics_router() + Self::history_router() + Self::why_router() + Self::watches_router()).list_all()
    }

    /// Ends every watch the session started.
    pub fn shutdown(&self) {
        self.watches.shutdown();
        if let Some(disk) = &self.disk {
            disk.cancel();
        }
    }

    /// Measures with the shared sampler, waiting until at least `wait` has passed since its last reading so rates mean
    /// something.
    pub(crate) async fn measure_public(
        &self,
        wait: Duration,
        processes: usize,
    ) -> Result<(macmetry_core::SystemInfo, Capabilities, Snapshot), String> {
        self.measure(wait, processes).await
    }

    async fn measure(
        &self,
        wait: Duration,
        processes: usize,
    ) -> Result<(macmetry_core::SystemInfo, Capabilities, Snapshot), String> {
        let sampler = self.sampler.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = sampler.lock();
            let sampler = guard.get_or_insert_with(Sampler::new);
            if let Some(missing) = wait.checked_sub(sampler.idle_for()) {
                std::thread::sleep(missing);
            }
            let snapshot = sampler.sample(SampleOptions {
                processes: processes > 0,
                top_processes: processes,
                ..Default::default()
            });
            (sampler.system().clone(), sampler.capabilities(), snapshot)
        })
        .await
        .map_err(|e| format!("The measurement failed: {e}"))
    }

    fn open_history(&self) -> Result<Store, String> {
        Store::open_read_only(&self.history).map_err(|e| e.to_string())
    }
}

#[tool_router(router = metrics_router, vis = "pub(crate)")]
impl MacmetryServer {
    #[tool(
        description = "Describe this Mac: model, chip, architecture (Intel or Apple silicon), cores, memory and macOS version, and which kinds of readings it can provide (a desktop has no battery; Intel has no efficiency cores). Start here.",
        title = "About this Mac",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn system_info(&self) -> CallToolResult {
        let sampler = self.sampler.clone();
        let result = tokio::task::spawn_blocking(move || {
            let mut guard = sampler.lock();
            let sampler = guard.get_or_insert_with(Sampler::new);
            (sampler.system().clone(), sampler.capabilities())
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|(system, capabilities)| json(&serde_json::json!({ "system": system, "can_read": capabilities })));
        reply(result)
    }

    #[tool(
        description = "Whether the physical drives are healthy, from what each one reports about itself (SMART): a grade with its reasons, life used, spare space, temperature, bytes written and errors. A number a drive does not report is null, not zero; most USB drives report nothing. A lifetime estimate appears after two weeks of recorded history. Serial numbers are never returned.",
        title = "Drive health",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn drive_health(&self) -> CallToolResult {
        let history = self.history.clone();
        let result = tokio::task::spawn_blocking(move || drive_report(&history)).await;
        reply(result.unwrap_or_else(|e| Err(format!("The drives could not be read: {e}"))))
    }

    #[tool(
        description = "Which apps use the network: what each one moves now (measured over about a second) and, from the recorded history, today and this month, with how good the connection is (kind, link speed, VPN on or off, Wi-Fi signal). Bytes and app names only: no addresses, router, DNS servers or destinations. `apps_now` and `recorded` are null when they cannot be read.",
        title = "Network use by app",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn network_usage(&self) -> CallToolResult {
        let history = self.history.clone();
        let result = tokio::task::spawn_blocking(move || network_report(&history)).await;
        reply(result.unwrap_or_else(|e| Err(format!("The network could not be read: {e}"))))
    }

    #[tool(
        description = "What is plugged in: USB and Thunderbolt devices with the speed each runs at and, where the device says so, the fastest it supports; `slow` lists the ones held back by a port, cable or hub; battery levels of wireless accessories. Device names are what the devices call themselves and can contain a person's name. Serial numbers and addresses are never read out.",
        title = "Connected devices",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn devices(&self) -> CallToolResult {
        let result = tokio::task::spawn_blocking(|| json(&accessories::peripherals(&mut usb::Reader::default()))).await;
        reply(result.unwrap_or_else(|e| Err(format!("The devices could not be read: {e}"))))
    }

    #[tool(
        description = "Measure everything now: CPU (total, per core), memory (used, wired, compressed, swap, pressure), disks (space and throughput), network (speed per interface, no addresses), GPU, temperatures and fans, power, battery, thermal pressure and the busiest processes. Parts this Mac does not have are left out. Use `sections` to ask for only what you need.",
        title = "Measure now",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn snapshot(&self, Parameters(a): Parameters<args::Snapshot>) -> CallToolResult {
        reply(
            async {
                let wait = a.wait_ms.unwrap_or(1000);
                if !(MIN_WAIT_MS..=MAX_WAIT_MS).contains(&wait) {
                    return Err(format!("wait_ms must be between {MIN_WAIT_MS} and {MAX_WAIT_MS}."));
                }
                let processes = a.processes.unwrap_or(5);
                if processes > 50 {
                    return Err("processes can be at most 50; use the processes tool for a longer list.".into());
                }
                let sections = a.sections.filter(|s| !s.is_empty());
                if let Some(bad) = sections.iter().flatten().find(|s| !SECTIONS.contains(&s.as_str())) {
                    return Err(format!("`{bad}` is not a section. Choose from: {}.", SECTIONS.join(", ")));
                }
                let wants_processes = sections.as_ref().is_none_or(|s| s.iter().any(|x| x == "processes"));
                let (_, _, snapshot) =
                    self.measure(Duration::from_millis(wait), if wants_processes { processes } else { 0 }).await?;
                let snapshot = for_assistant(snapshot);
                let snapshot = match &sections {
                    Some(s) => pick_sections(snapshot, s)?,
                    None => snapshot,
                };
                json(&snapshot)
            }
            .await,
        )
    }

    #[tool(
        description = "The busiest processes, sorted by CPU, memory or disk use, with their CPU percentage (of one core, so 200 means two cores), memory footprint, threads, user and disk throughput. Only processes of the current user are visible without administrator rights.",
        title = "Busiest processes",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn processes(&self, Parameters(a): Parameters<args::Processes>) -> CallToolResult {
        reply(
            async {
                let sort = match a.sort.as_deref() {
                    None => ProcessSort::Cpu,
                    Some(key) => ProcessSort::from_key(key).ok_or_else(|| {
                        format!("`{key}` is not a sort. Use cpu, memory, disk_read, disk_write, wakeups, threads, cpu_time or name.")
                    })?,
                };
                let limit = a.limit.unwrap_or(15);
                if !(1..=MAX_PROCESSES).contains(&limit) {
                    return Err(format!("limit must be between 1 and {MAX_PROCESSES}."));
                }
                let state = self.processes.clone();
                let all = tokio::task::spawn_blocking(move || {
                    let mut guard = state.lock();
                    let state = guard
                        .get_or_insert_with(|| Processes { collector: ProcessCollector::new(), last: Instant::now() });
                    // CPU use is a rate; the first reading needs something to compare with.
                    let wait = Duration::from_millis(800).saturating_sub(state.last.elapsed());
                    std::thread::sleep(wait);
                    let elapsed = state.last.elapsed().as_millis() as u64;
                    state.last = Instant::now();
                    state.collector.sample(elapsed)
                })
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
                let mut picked = top(&all, sort, limit, a.filter.as_deref());
                without_paths(&mut picked);
                json(&picked)
            }
            .await,
        )
    }

    #[tool(
        description = "Temperatures (CPU cores, GPU, storage, battery...), fan speeds, power draw by component and thermal pressure. A hot Mac that is not slowing down has `nominal` pressure; `moderate`, `heavy` and `trapping` mean macOS is reducing speed to cool off.",
        title = "Temperatures, fans and power",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn sensors(&self) -> CallToolResult {
        reply(
            async {
                let (_, capabilities, snapshot) = self.measure(Duration::from_millis(500), 0).await?;
                json(&serde_json::json!({
                    "temperatures": snapshot.sensors.as_ref().map(|s| &s.temperatures),
                    "fans": snapshot.sensors.as_ref().map(|s| &s.fans),
                    "voltages_v": snapshot.sensors.as_ref().map(|s| &s.voltages),
                    "currents_a": snapshot.sensors.as_ref().map(|s| &s.currents),
                    "power": snapshot.power,
                    "gpu_temperatures_c": snapshot.gpus.iter().map(|g| (g.name.clone(), g.temperature_c)).collect::<Vec<_>>(),
                    "thermal_pressure": snapshot.thermal_pressure,
                    "has_temperature_sensors": capabilities.temperatures,
                    "has_fans": capabilities.fans,
                }))
            }
            .await,
        )
    }

    #[tool(
        description = "The battery: charge, whether it is charging, health (maximum capacity against design), cycle count, temperature and power. A Mac without a battery says so.",
        title = "Battery",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn battery(&self) -> CallToolResult {
        reply(match tokio::task::spawn_blocking(battery::read).await {
            Ok(Ok(battery)) => json(&battery),
            Ok(Err(e)) if e.is_unsupported() => Ok("This Mac has no battery.".to_string()),
            Ok(Err(e)) => Err(e.to_string()),
            Err(e) => Err(e.to_string()),
        })
    }

    #[tool(
        description = "Which apps keep this Mac or its display from sleeping right now, what each one holds awake and for how long. The words a program gave as its reason are not included, since they can name a document or a site.",
        title = "What keeps the Mac awake",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn keeping_awake(&self) -> CallToolResult {
        reply(match tokio::task::spawn_blocking(awake::read).await {
            Ok(Ok(found)) => {
                let now = now_ms();
                json(
                    &found
                        .iter()
                        .map(|k| {
                            serde_json::json!({
                                "app": k.app,
                                "is_app": k.is_app,
                                "keeps_awake": k.kinds,
                                "for_secs": k.since_ms.map(|at| now.saturating_sub(at) / 1000),
                            })
                        })
                        .collect::<Vec<_>>(),
                )
            }
            Ok(Err(e)) => Err(e.to_string()),
            Err(e) => Err(e.to_string()),
        })
    }

    #[tool(
        description = "Every metric the history and the watches understand: its key, name and unit.",
        title = "List metrics",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_metrics(&self) -> CallToolResult {
        reply(json(
            &Metric::ALL
                .iter()
                .map(|m| serde_json::json!({ "key": m.key(), "name": m.label(), "unit": m.unit() }))
                .collect::<Vec<_>>(),
        ))
    }
}

#[tool_router(router = history_router, vis = "pub(crate)")]
impl MacmetryServer {
    #[tool(
        description = "How one metric changed over the last minutes, hours or days, from the history macmetry recorded (the app, or `macmetry record`, must have been running). Each point has the average, lowest and highest value of the time it covers. The history keeps 24 hours at one second and 30 days at one minute.",
        title = "History of a metric",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn history_query(&self, Parameters(a): Parameters<args::History>) -> CallToolResult {
        reply(
            async {
                let metric = parse_metrics(std::slice::from_ref(&a.metric))?[0];
                let since = parse_duration(a.since.as_deref().unwrap_or("1h"))?;
                let points = a.points.unwrap_or(60);
                if !(2..=500).contains(&points) {
                    return Err("points must be between 2 and 500.".into());
                }
                let store = self.open_history()?;
                let end = now_ms();
                let series = store.query(metric, end.saturating_sub(since), end, points).map_err(|e| e.to_string())?;
                let round = |v: f64| (v * 100.0).round() / 100.0;
                let (min, max) = series.points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.min), hi.max(p.max)));
                let mean = series.points.iter().map(|p| p.avg).sum::<f64>() / series.points.len().max(1) as f64;
                json(&serde_json::json!({
                    "metric": metric.key(),
                    "name": metric.label(),
                    "unit": metric.unit(),
                    "each_point_covers_seconds": series.resolution_ms / 1000,
                    "summary": if series.points.is_empty() { serde_json::Value::Null } else { serde_json::json!({
                        "lowest": format_value(metric, min), "average": format_value(metric, mean), "highest": format_value(metric, max),
                    }) },
                    "points": series.points.iter().map(|p| serde_json::json!({
                        "time": macmetry_core::series::rfc3339(p.ts_ms), "avg": round(p.avg), "min": round(p.min), "max": round(p.max),
                    })).collect::<Vec<_>>(),
                }))
            }
            .await,
        )
    }

    #[tool(
        description = "Which apps used the CPU, memory and disk over the last hours or days, from the history macmetry recorded (the app or `macmetry record` must have been running, with app history on). Without `app`, each app's totals, the biggest writers first; with it, that app over time. CPU is a percentage of one core. Energy, in joules, is given only where the Mac counts it (Apple silicon). Only app names are recorded: no paths or arguments.",
        title = "What apps used",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn app_usage(&self, Parameters(a): Parameters<args::AppUsage>) -> CallToolResult {
        reply(
            async {
                let since = parse_duration(a.since.as_deref().unwrap_or("24h"))?;
                let limit = a.limit.unwrap_or(15);
                if !(1..=MAX_PROCESSES).contains(&limit) {
                    return Err(format!("limit must be between 1 and {MAX_PROCESSES}."));
                }
                let store = self.open_history()?;
                let end = now_ms();
                let from = end.saturating_sub(since);
                match a.app.as_deref() {
                    Some(app) => {
                        let points = store.app_series(app, from, end, limit).map_err(|e| e.to_string())?;
                        json(&serde_json::json!({ "app": app, "points": points }))
                    }
                    None => json(&serde_json::json!({
                        "apps": store.app_totals(from, end, limit).map_err(|e| e.to_string())?,
                    })),
                }
            }
            .await,
        )
    }

    #[tool(
        description = "How much energy this Mac used per day, from the recorded history, and its cost when the person set a price in the app. A day marked `parts` counts only the processor and the graphics, so the Mac drew more than that from the wall; time macmetry was not recording is missing.",
        title = "Energy used",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn energy_usage(&self, Parameters(a): Parameters<args::EnergyUsage>) -> CallToolResult {
        reply(
            async {
                let days = a.days.unwrap_or(7);
                if !(1..=MAX_REPORT_DAYS).contains(&days) {
                    return Err(format!("days must be between 1 and {MAX_REPORT_DAYS}."));
                }
                let report = self
                    .open_history()?
                    .energy_report(now_ms(), system::utc_offset_ms(), days, energy_price())
                    .map_err(|e| e.to_string())?;
                json(&report)
            }
            .await,
        )
    }
}

#[tool_router(router = why_router, vis = "pub(crate)")]
impl MacmetryServer {
    #[tool(
        description = "Why this Mac may be slow right now: the findings, worst first, each naming the app behind it when one stands out, with the readings beside what is usual at this hour. Ask this first when someone says their Mac is slow. The findings are rules of thumb, so check them against the evidence.",
        title = "Why is it slow",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn diagnose(&self) -> CallToolResult {
        reply(
            async {
                let (_, _, snapshot) = self.measure(Duration::from_secs(1), EVERY_PROCESS).await?;
                let history = self.history.clone();
                let found = tokio::task::spawn_blocking(move || {
                    let apps = group_by_app(&snapshot.processes);
                    let store = Store::open_read_only(&history).ok();
                    diagnose_now(store.as_ref(), snapshot, &apps, system::utc_offset_ms())
                })
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
                json(&found)
            }
            .await,
        )
    }

    #[tool(
        description = "What happened to this Mac, oldest first: restarts, sleeps, slowing because of heat, the charger, alerts, app crashes, kernel panics and processor spikes with the app behind each. Times are Unix milliseconds. Apps are named only for the time their use was being recorded.",
        title = "What happened",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn timeline(&self, Parameters(a): Parameters<args::Timeline>) -> CallToolResult {
        reply(
            async {
                let since = parse_duration(a.since.as_deref().unwrap_or("24h")).map_err(|e| e.to_string())?;
                let now = now_ms();
                let from = now.saturating_sub(since.min(MAX_TIMELINE_MS));
                let history = self.history.clone();
                let found = tokio::task::spawn_blocking(move || {
                    let mut found = match Store::open_read_only(&history) {
                        Ok(store) => store.timeline(from, now, system::utc_offset_ms()).map_err(|e| e.to_string())?,
                        Err(_) => Vec::new(),
                    };
                    found.extend(reports::since(from));
                    found.sort_by_key(|h| h.ts_ms);
                    // The newest matter most when there are too many to send.
                    let skip = found.len().saturating_sub(MAX_HAPPENINGS);
                    Ok::<_, String>(found.split_off(skip))
                })
                .await
                .map_err(|e| e.to_string())??;
                json(&found)
            }
            .await,
        )
    }
}

#[tool_router(router = watches_router, vis = "pub(crate)")]
impl MacmetryServer {
    #[tool(
        description = "Start following a few metrics live, for example while you ask the person to open an app. Readings are kept in a short buffer; call watch_read to get them and watch_stop when done. At most 4 watches run at once, and one nobody reads for 5 minutes stops by itself.",
        title = "Start a watch",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn watch_start(&self, Parameters(a): Parameters<args::WatchStart>) -> CallToolResult {
        reply(
            async {
                let metrics = parse_metrics(&a.metrics)?;
                let interval = a.interval_secs.unwrap_or(2.0);
                if !(1.0..=60.0).contains(&interval) {
                    return Err("interval_secs must be between 1 and 60.".into());
                }
                let keep = a.max_points.unwrap_or(DEFAULT_KEPT);
                if !(10..=MAX_KEPT).contains(&keep) {
                    return Err(format!("max_points must be between 10 and {MAX_KEPT}."));
                }
                json(&self.watches.start(metrics, Duration::from_secs_f64(interval), keep)?)
            }
            .await,
        )
    }

    #[tool(
        description = "Read what a watch collected. Pass the previous call's `next_since_ms` as `since_ms` to get only the new readings.",
        title = "Read a watch",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn watch_read(&self, Parameters(a): Parameters<args::WatchRead>) -> CallToolResult {
        reply(self.watches.read(&a.id, a.since_ms).and_then(|r| json(&r)))
    }

    #[tool(
        description = "Stop a watch started with watch_start and free it. Call it when you have the readings you need; a watch left running keeps measuring until it goes unread for 5 minutes.",
        title = "Stop a watch",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn watch_stop(&self, Parameters(a): Parameters<args::WatchStop>) -> CallToolResult {
        reply(self.watches.stop(&a.id).map(|()| format!("Stopped {}.", a.id)))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for MacmetryServer {
    fn get_info(&self) -> ServerConfig {
        InitializeResult::new(ServerCapabilities::builder().enable_tools().enable_prompts().enable_resources().build())
            .with_instructions(
                "macmetry reads the performance of the Mac it runs on: CPU, memory, disk, network, GPU, temperatures, fans, \
                 power, battery and processes. Every tool only reads; nothing here changes the Mac. Start with system_info \
                 to see what this Mac can report, then snapshot (use `sections` to save tokens). For trends use \
                 history_query; to follow something while the person does it, use watch_start and watch_read. \
                 Read the resource macmetry://guide for the tools by question, and the prompts such as why_is_my_mac_slow \
                 for a ready plan.",
            )
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, McpError> {
        Ok(ListPromptsResult::with_all_items(crate::prompts::list()))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, McpError> {
        crate::prompts::get(&request.name, request.arguments.as_ref())
            .map(Into::into)
            .map_err(|e| McpError::invalid_params(e, None))
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        Ok(crate::resources::list())
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, McpError> {
        Ok(crate::resources::templates())
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        self.read_uri(&request.uri).await.map(Into::into).map_err(|e| McpError::invalid_params(e, None))
    }
}
