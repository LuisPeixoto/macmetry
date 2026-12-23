//! The commands behind the Disk view: scan, map, lists, removal and live activity.
//!
//! Only one scan and one duplicate search run at a time, and at most one trace. Removal goes through a plan whose
//! token works once, so nothing is removed that the person did not confirm.

use macmetry_core::{DiskProcess, FileEvent, Service};
use macmetry_disk::{
    DuplicateGroup, Entry, FileFilter, FileHit, Growth, History, MapNode, Mode, Outcome, Plan, Progress, Remover,
    Rules, ScanOptions, Suggestion, Tree, check_duplicates, cleanup, duplicates, files, scan,
};
use macmetry_sys::fs_trace::{self, End, Stop};
use macmetry_sys::process::ProcessCollector;
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{State, async_runtime};
use tauri_plugin_dialog::DialogExt;

/// The events kept for the interface between two reads.
const MAX_EVENTS: usize = 500;
/// A trace nobody is reading is stopped: the window was closed or hidden, or the page is gone.
const UNREAD: Duration = Duration::from_secs(10);

#[derive(Default)]
struct ScanJob {
    progress: Arc<Progress>,
    cancel: Arc<AtomicBool>,
    running: bool,
    root: String,
    started: Option<Instant>,
    error: Option<String>,
}

#[derive(Default)]
struct DuplicateJob {
    cancel: Arc<AtomicBool>,
    read: Arc<AtomicU64>,
    running: bool,
    /// The groups of the last finished search, which removal is checked against.
    groups: Option<Vec<DuplicateGroup>>,
}

#[derive(Default)]
struct TraceJob {
    stop: Stop,
    running: bool,
    started: Option<Instant>,
    last_read: Option<Instant>,
    events: VecDeque<FileEvent>,
    error: Option<String>,
    end: Option<&'static str>,
}

pub struct DiskState {
    /// Shared so a long duplicate search does not keep the map waiting.
    tree: Arc<Mutex<Option<Arc<Tree>>>>,
    scan: Arc<Mutex<ScanJob>>,
    duplicates: Arc<Mutex<DuplicateJob>>,
    remover: Arc<Mutex<Remover>>,
    trace: Arc<Mutex<TraceJob>>,
    processes: Mutex<Option<(ProcessCollector, Instant)>>,
}

fn home() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into());
    home.canonicalize().unwrap_or(home)
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl DiskState {
    pub fn new() -> Self {
        let rules = Rules::for_home(&home(), &macmetry_store::data_dir());
        Self {
            tree: Arc::default(),
            scan: Arc::default(),
            duplicates: Arc::default(),
            remover: Arc::new(Mutex::new(Remover::new(rules))),
            trace: Arc::default(),
            processes: Mutex::new(None),
        }
    }

    /// Ends a running trace and scan; called when the app quits.
    pub fn shut_down(&self) {
        self.trace.lock().stop.stop();
        self.scan.lock().cancel.store(true, Ordering::Relaxed);
        self.duplicates.lock().cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Serialize)]
pub struct Summary {
    root: String,
    total: u64,
    items: u64,
    denied: u64,
    unaccounted: u64,
    shared: u64,
    volume_total: Option<u64>,
    volume_free: Option<u64>,
    scanned_at_ms: u64,
    took_ms: u64,
}

fn summary(tree: &Tree) -> Summary {
    Summary {
        root: tree.root.display().to_string(),
        total: tree.total(),
        items: tree.items,
        denied: tree.denied,
        unaccounted: tree.unaccounted(),
        shared: tree.shared(),
        volume_total: tree.volume.map(|v| v.total),
        volume_free: tree.volume.map(|v| v.free),
        scanned_at_ms: tree.scanned_at_ms,
        took_ms: tree.took_ms,
    }
}

#[derive(Serialize)]
pub struct ScanStatus {
    running: bool,
    root: String,
    items: u64,
    bytes: u64,
    seconds: u64,
    current: String,
    error: Option<String>,
    /// The finished scan, which the lists read from.
    result: Option<Summary>,
}

#[tauri::command]
pub fn disk_scan_start(
    app_state: State<crate::state::AppState>,
    disk: State<DiskState>,
    root: String,
) -> Result<(), String> {
    let mut job = disk.scan.lock();
    if job.running {
        return Err("A scan is already running.".into());
    }
    if !Path::new(&root).is_absolute() {
        return Err("Choose a folder.".into());
    }
    *job = ScanJob { running: true, root: root.clone(), started: Some(Instant::now()), ..Default::default() };
    let (progress, cancel) = (job.progress.clone(), job.cancel.clone());
    let (shared_job, tree_slot, duplicates) = (disk.scan.clone(), disk.tree.clone(), disk.duplicates.clone());
    let remember = app_state.shared.settings.read().remember_scans;
    std::thread::Builder::new()
        .name("macmetry-scan".into())
        .spawn(move || {
            let result = scan(Path::new(&root), ScanOptions::default(), &progress, &cancel);
            let mut error = None;
            match result {
                Ok(tree) => {
                    if remember
                        && let Err(e) = History::open(&macmetry_store::scans_path()).and_then(|mut h| h.record(&tree))
                    {
                        tracing::warn!("Could not remember the scan: {e}");
                    }
                    *tree_slot.lock() = Some(Arc::new(tree));
                    duplicates.lock().groups = None;
                }
                Err(macmetry_disk::ScanError::Cancelled) => {}
                Err(e) => error = Some(e.to_string()),
            }
            let mut job = shared_job.lock();
            (job.running, job.error) = (false, error);
        })
        .map(|_| ())
        .map_err(|e| {
            job.running = false;
            format!("Could not start the scan: {e}")
        })
}

#[tauri::command]
pub fn disk_scan_cancel(disk: State<DiskState>) {
    disk.scan.lock().cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub fn disk_scan_status(disk: State<DiskState>) -> ScanStatus {
    let job = disk.scan.lock();
    ScanStatus {
        running: job.running,
        root: job.root.clone(),
        items: job.progress.items.load(Ordering::Relaxed),
        bytes: job.progress.bytes.load(Ordering::Relaxed),
        seconds: job.started.map_or(0, |s| s.elapsed().as_secs()),
        current: job.progress.current(),
        error: job.error.clone(),
        result: disk.tree.lock().as_deref().map(summary),
    }
}

/// The system dialog to pick a folder. `None` when the person cancelled.
#[tauri::command]
pub async fn disk_choose_folder(app: tauri::AppHandle) -> Option<String> {
    app.dialog().file().blocking_pick_folder().and_then(|p| p.into_path().ok()).map(|p| p.display().to_string())
}

#[derive(Serialize)]
pub struct Crumb {
    id: u32,
    name: String,
}

#[derive(Serialize)]
pub struct FolderView {
    id: u32,
    path: String,
    size: u64,
    crumbs: Vec<Crumb>,
    entries: Vec<Entry>,
    map: MapNode,
}

fn with_tree<T>(disk: &DiskState, f: impl FnOnce(&Tree) -> T) -> Result<T, String> {
    let tree = disk.tree.lock().clone();
    tree.as_deref().map(f).ok_or_else(|| "Scan a disk first.".into())
}

/// One folder: its path from the root, what is inside, and the pieces of the map.
#[tauri::command]
pub async fn disk_folder(disk: State<'_, DiskState>, id: u32, expand: bool) -> Result<FolderView, String> {
    with_tree(&disk, |tree| {
        let folder = tree.folder(id).ok_or("That folder is no longer in the scan.")?;
        let mut crumbs = Vec::new();
        let mut at = id;
        while let Some(f) = tree.folder(at) {
            crumbs.push(Crumb { id: at, name: f.name.to_string() });
            if at == 0 {
                break;
            }
            at = f.parent;
        }
        crumbs.reverse();
        let mut entries = tree.list(id, expand);
        // A folder of a hundred thousand small files must not reach the page whole.
        entries.truncate(2000);
        Ok(FolderView {
            id,
            path: tree.path_of(id).map(|p| p.display().to_string()).unwrap_or_default(),
            size: folder.size,
            crumbs,
            entries,
            map: tree.map(id, 3).ok_or("That folder is no longer in the scan.")?,
        })
    })?
}

/// Which of these may not be removed.
#[tauri::command]
pub async fn disk_locked(disk: State<'_, DiskState>, paths: Vec<String>) -> Result<Vec<String>, String> {
    let remover = disk.remover.lock();
    Ok(paths.into_iter().take(2000).filter(|p| remover.refusal(p).is_some()).collect())
}

/// The folder to open to see this path: itself when it is a folder, else the one holding it.
#[tauri::command]
pub async fn disk_find(disk: State<'_, DiskState>, path: String) -> Result<Option<u32>, String> {
    let path = Path::new(&path);
    with_tree(&disk, |tree| tree.find(path).or_else(|| path.parent().and_then(|p| tree.find(p))))
}

#[tauri::command]
pub async fn disk_search(disk: State<'_, DiskState>, text: String) -> Result<Vec<Entry>, String> {
    with_tree(&disk, |tree| tree.search(&text, 100))
}

#[tauri::command]
pub async fn disk_files(disk: State<'_, DiskState>, filter: FileFilter) -> Result<Vec<FileHit>, String> {
    with_tree(&disk, |tree| files(tree, filter, now_secs(), 2000))
}

#[tauri::command]
pub async fn disk_cleanup(disk: State<'_, DiskState>) -> Result<Vec<Suggestion>, String> {
    let home = home();
    with_tree(&disk, |tree| cleanup(tree, &home, now_secs()))
}

#[derive(Serialize)]
pub struct DuplicateStatus {
    running: bool,
    read: u64,
    groups: Option<Vec<DuplicateGroup>>,
}

#[tauri::command]
pub fn disk_duplicates_start(disk: State<DiskState>) -> Result<(), String> {
    let mut job = disk.duplicates.lock();
    if job.running {
        return Ok(());
    }
    let Some(scanned) = disk.tree.lock().clone() else { return Err("Scan a disk first.".into()) };
    *job = DuplicateJob { running: true, ..Default::default() };
    let (cancel, read) = (job.cancel.clone(), job.read.clone());
    let shared = disk.duplicates.clone();
    std::thread::Builder::new()
        .name("macmetry-duplicates".into())
        .spawn(move || {
            let home = home();
            let groups = duplicates(&scanned, &home, 1_000_000, &cancel, &read);
            let mut job = shared.lock();
            job.running = false;
            job.groups = (!cancel.load(Ordering::Relaxed)).then_some(groups);
        })
        .map(|_| ())
        .map_err(|e| {
            job.running = false;
            format!("Could not start: {e}")
        })
}

#[tauri::command]
pub fn disk_duplicates_cancel(disk: State<DiskState>) {
    disk.duplicates.lock().cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub fn disk_duplicates_status(disk: State<DiskState>) -> DuplicateStatus {
    let job = disk.duplicates.lock();
    DuplicateStatus { running: job.running, read: job.read.load(Ordering::Relaxed), groups: job.groups.clone() }
}

/// What grew between the last two scans of the folder that is open.
#[tauri::command]
pub async fn disk_growth(disk: State<'_, DiskState>) -> Result<Option<Growth>, String> {
    let root = with_tree(&disk, |t| t.root.clone())?;
    if !macmetry_store::scans_path().exists() {
        return Ok(None);
    }
    History::open_read_only(&macmetry_store::scans_path())
        .and_then(|h| h.growth(&root, 20))
        .map_err(|e| format!("Could not read the earlier scans: {e}"))
}

#[tauri::command]
pub fn disk_history_clear() -> Result<(), String> {
    if !macmetry_store::scans_path().exists() {
        return Ok(());
    }
    History::open(&macmetry_store::scans_path()).and_then(|h| h.clear()).map_err(|e| e.to_string())
}

/// Checks and measures what the person chose. Removing needs the token this returns.
#[tauri::command]
pub async fn disk_plan(disk: State<'_, DiskState>, paths: Vec<String>) -> Result<Plan, String> {
    if let Some(groups) = &disk.duplicates.lock().groups {
        check_duplicates(groups, &paths)?;
    }
    let remover = disk.remover.clone();
    async_runtime::spawn_blocking(move || remover.lock().plan(&paths)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn disk_execute(disk: State<'_, DiskState>, token: String, mode: Mode) -> Result<Vec<Outcome>, String> {
    let remover = disk.remover.clone();
    let done = async_runtime::spawn_blocking(move || remover.lock().execute(&token, mode))
        .await
        .map_err(|e| e.to_string())??;
    let removed: Vec<&Outcome> = done.iter().filter(|o| o.error.is_none()).collect();
    if let Some(tree) = disk.tree.lock().as_mut() {
        let tree = Arc::make_mut(tree);
        for outcome in &removed {
            tree.forget(Path::new(&outcome.path));
        }
    }
    if let Some(groups) = disk.duplicates.lock().groups.as_mut() {
        for group in groups.iter_mut() {
            group.copies.retain(|c| !removed.iter().any(|o| o.path == c.path));
        }
        groups.retain(|g| g.copies.len() > 1);
    }
    Ok(done)
}

/// Runs a system program with a path as its own argument; no shell is involved.
fn system(program: &str, args: &[&str]) -> Result<(), String> {
    std::process::Command::new(program)
        .args(args)
        .spawn()
        .map(|mut child| {
            // Reaped in the background so no defunct process stays.
            std::thread::spawn(move || child.wait());
        })
        .map_err(|e| format!("Could not open it: {e}"))
}

fn existing(path: &str) -> Result<&str, String> {
    if Path::new(path).is_absolute() && Path::new(path).symlink_metadata().is_ok() {
        Ok(path)
    } else {
        Err("It no longer exists.".into())
    }
}

#[tauri::command]
pub fn disk_reveal(path: String) -> Result<(), String> {
    system("/usr/bin/open", &["-R", existing(&path)?])
}

#[tauri::command]
pub fn disk_quick_look(path: String) -> Result<(), String> {
    system("/usr/bin/qlmanage", &["-p", existing(&path)?])
}

#[tauri::command]
pub fn disk_open_trash() -> Result<(), String> {
    system("/usr/bin/open", &[&home().join(".Trash").display().to_string()])
}

#[tauri::command]
pub fn disk_open_full_access() -> Result<(), String> {
    system("/usr/bin/open", &["x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles"])
}

/// The processes reading or writing since the last call.
#[tauri::command]
pub async fn disk_activity(disk: State<'_, DiskState>) -> Result<Vec<DiskProcess>, String> {
    let mut guard = disk.processes.lock();
    let Some((collector, last)) = guard.as_mut() else {
        *guard = Some((ProcessCollector::new(), Instant::now()));
        return Ok(Vec::new());
    };
    let elapsed = last.elapsed().as_millis() as u64;
    let samples = collector.sample(elapsed.max(1)).map_err(|e| e.to_string())?;
    *last = Instant::now();
    Ok(macmetry_sys::disk_activity::disk_processes(&samples))
}

#[derive(Serialize)]
pub struct Seen {
    #[serde(flatten)]
    event: FileEvent,
    /// Set when the process is a part of macOS with a plain name.
    service: Option<Service>,
}

#[derive(Serialize)]
pub struct TraceStatus {
    running: bool,
    /// Seconds left before it stops by itself.
    left: u64,
    events: Vec<Seen>,
    error: Option<String>,
    end: Option<&'static str>,
}

/// Stops the trace when nobody has read it for a while.
fn watch(stop: Stop, trace: Arc<Mutex<TraceJob>>) {
    std::thread::spawn(move || {
        while !stop.is_stopped() {
            std::thread::sleep(Duration::from_secs(1));
            let job = trace.lock();
            if !job.running {
                break;
            }
            if job.last_read.is_some_and(|read| read.elapsed() > UNREAD) {
                stop.stop();
            }
        }
    });
}

#[tauri::command]
pub fn disk_trace_start(disk: State<DiskState>, language: String) -> Result<(), String> {
    let mut job = disk.trace.lock();
    if job.running {
        return Ok(());
    }
    *job = TraceJob { running: true, last_read: Some(Instant::now()), ..Default::default() };
    watch(job.stop.clone(), disk.trace.clone());
    let (stop, shared) = (job.stop.clone(), disk.trace.clone());
    // Only these two sentences can reach the script that asks for the password.
    let prompt = if language == "pt-BR" {
        "O macmetry quer ver a atividade do disco por até 10 minutos."
    } else {
        "macmetry wants to watch disk activity for up to 10 minutes."
    };
    std::thread::Builder::new()
        .name("macmetry-trace".into())
        .spawn(move || {
            let result = fs_trace::run(fs_trace::MAX_SECONDS, prompt, &stop, &mut |event| {
                let mut job = shared.lock();
                // The clock of the time limit starts with the first event, after the password.
                job.started.get_or_insert_with(Instant::now);
                if job.events.len() >= MAX_EVENTS {
                    job.events.pop_front();
                }
                job.events.push_back(event);
            });
            let mut job = shared.lock();
            job.running = false;
            match result {
                Ok(End::Cancelled) => job.end = Some("cancelled"),
                Ok(End::TimeUp) => job.end = Some("time_up"),
                Ok(End::Stopped) => job.end = Some("stopped"),
                Err(e) => job.error = Some(e.to_string()),
            }
        })
        .map(|_| ())
        .map_err(|e| {
            job.running = false;
            format!("Could not start: {e}")
        })
}

#[tauri::command]
pub fn disk_trace_stop(disk: State<DiskState>) {
    disk.trace.lock().stop.stop();
}

/// The events since the last read, which are then forgotten: file names are shown, never stored.
#[tauri::command]
pub fn disk_trace_read(disk: State<DiskState>) -> TraceStatus {
    let mut job = disk.trace.lock();
    job.last_read = Some(Instant::now());
    let elapsed = job.started.map_or(0, |s| s.elapsed().as_secs());
    TraceStatus {
        running: job.running,
        left: u64::from(fs_trace::MAX_SECONDS).saturating_sub(elapsed),
        events: job.events.drain(..).map(|event| Seen { service: Service::of(&event.process), event }).collect(),
        error: job.error.clone(),
        end: job.end,
    }
}
