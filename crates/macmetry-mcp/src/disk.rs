//! The disk tools. They return file and folder paths, which can say a lot about a person, so they exist only when the
//! server is started with `--allow-disk-paths`. Like every other tool they only read: nothing is removed, nothing is
//! written, and no password is ever asked for.

use crate::server::{MacmetryServer, json};
use macmetry_disk::{Category, FileFilter, History, Progress, ScanOptions, Tree, cleanup, duplicates, files, scan};
use macmetry_sys::process::ProcessCollector;
use parking_lot::Mutex;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a scan answers further questions before the folder is read again.
const FRESH: Duration = Duration::from_secs(300);
const MAX_ROWS: usize = 100;

pub(crate) struct DiskAccess {
    /// The scans the app and the command line remembered, only ever read.
    scans: PathBuf,
    last: Mutex<Option<(Instant, Arc<Tree>)>>,
    cancel: AtomicBool,
}

impl DiskAccess {
    pub(crate) fn new(scans: PathBuf) -> Self {
        Self { scans, last: Mutex::new(None), cancel: AtomicBool::new(false) }
    }

    pub(crate) fn cancel(&self) {
        self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    fn tree(&self, path: &Path) -> Result<Arc<Tree>, String> {
        let mut last = self.last.lock();
        if let Some((at, tree)) = last.as_ref()
            && at.elapsed() < FRESH
            && tree.root == path
        {
            return Ok(tree.clone());
        }
        let tree = scan(path, ScanOptions::default(), &Progress::default(), &self.cancel).map_err(|e| e.to_string())?;
        let tree = Arc::new(tree);
        *last = Some((Instant::now(), tree.clone()));
        Ok(tree)
    }
}

fn home() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into());
    home.canonicalize().unwrap_or(home)
}

fn folder(path: Option<String>, fallback: PathBuf) -> Result<PathBuf, String> {
    let path = path.map_or(fallback, PathBuf::from);
    if !path.is_absolute() {
        return Err("path must be absolute, for example /Users/name/Downloads.".into());
    }
    let path = path.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?;
    if path.is_dir() { Ok(path) } else { Err(format!("{} is not a folder.", path.display())) }
}

fn rows(limit: Option<usize>) -> Result<usize, String> {
    match limit.unwrap_or(20) {
        n @ 1..=MAX_ROWS => Ok(n),
        _ => Err(format!("limit must be between 1 and {MAX_ROWS}.")),
    }
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// What the scan could not see, so an answer is not read as the whole truth.
fn about(tree: &Tree) -> serde_json::Value {
    json!({
        "root": tree.root,
        "total_bytes": tree.total(),
        "unreadable_folders": tree.denied,
        "note": (tree.denied > 0).then_some("Some folders could not be read. Full Disk Access for the app running macmetry shows them."),
    })
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Scan {
    /// The absolute path of the folder or volume to measure (default `/`, the startup disk).
    pub path: Option<String>,
    /// How many entries to return (1 to 100, default 20).
    pub limit: Option<usize>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Largest {
    /// The absolute path of the folder to look in (default: the home folder).
    pub path: Option<String>,
    /// How many files to return (1 to 100, default 20).
    pub limit: Option<usize>,
    /// Only files of at least this many megabytes (1 MB is 1000000 bytes, default 100, at least 1).
    pub min_mb: Option<u64>,
    /// Only files not changed for this many days.
    pub older_than_days: Option<u32>,
    /// Only one kind: apps, developer, video, photos, documents, caches, other or system.
    pub category: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Duplicates {
    /// The absolute path of the folder to compare (default: the home folder). A large folder takes minutes.
    pub path: Option<String>,
    /// Only files of at least this many megabytes (default 1, at least 1).
    pub min_mb: Option<u64>,
    /// How many groups to return (1 to 100, default 20).
    pub limit: Option<usize>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Cleanup {
    /// The absolute path of the folder to look in (default: the home folder).
    pub path: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Growth {
    /// The folder or volume that was analyzed before (default `/`).
    pub path: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Activity {
    /// Seconds to measure (1 to 10, default 2).
    pub seconds: Option<u64>,
}

fn answer(result: Result<String, String>) -> CallToolResult {
    match result {
        Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
        Err(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
    }
}

impl MacmetryServer {
    async fn on_disk(
        &self,
        work: impl FnOnce(&DiskAccess) -> Result<String, String> + Send + 'static,
    ) -> CallToolResult {
        let Some(disk) = self.disk.clone() else {
            return answer(Err(
                "The disk tools are off. Start the server with `macmetry mcp --allow-disk-paths`.".into()
            ));
        };
        answer(tokio::task::spawn_blocking(move || work(&disk)).await.unwrap_or_else(|e| Err(e.to_string())))
    }
}

#[tool_router(router = disk_router, vis = "pub(crate)")]
impl MacmetryServer {
    #[tool(
        description = "What fills a folder or a disk: its biggest folders and files, with their sizes. Reading a whole startup disk takes some seconds; other disks can take minutes.",
        title = "Measure a folder",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn disk_scan(&self, Parameters(a): Parameters<Scan>) -> CallToolResult {
        self.on_disk(move |disk| {
            let limit = rows(a.limit)?;
            let tree = disk.tree(&folder(a.path, "/".into())?)?;
            let mut entries = tree.list(0, false);
            entries.truncate(limit);
            json(&json!({ "scan": about(&tree), "entries": entries }))
        })
        .await
    }

    #[tool(
        description = "The largest files under a folder, optionally only old ones or one kind.",
        title = "Largest files",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn disk_largest(&self, Parameters(a): Parameters<Largest>) -> CallToolResult {
        self.on_disk(move |disk| {
            let limit = rows(a.limit)?;
            let category = a
                .category
                .map(|k| Category::from_key(&k).ok_or_else(|| format!("`{k}` is not a category.")))
                .transpose()?;
            let filter = FileFilter {
                category,
                min_size: a.min_mb.unwrap_or(100).max(1).saturating_mul(1_000_000),
                older_than_days: a.older_than_days,
            };
            let tree = disk.tree(&folder(a.path, home())?)?;
            json(&json!({ "scan": about(&tree), "files": files(&tree, filter, now_secs(), limit) }))
        })
        .await
    }

    #[tool(
        description = "Files with identical content under a folder, compared byte by byte. Apps, caches, the Library, photo libraries and files only in iCloud are left out. It reads the files, so it can take minutes.",
        title = "Duplicate files",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn disk_duplicates(&self, Parameters(a): Parameters<Duplicates>) -> CallToolResult {
        self.on_disk(move |disk| {
            let limit = rows(a.limit)?;
            let min = a.min_mb.unwrap_or(1).max(1).saturating_mul(1_000_000);
            let tree = disk.tree(&folder(a.path, home())?)?;
            let mut groups = duplicates(&tree, &home(), min, &disk.cancel, &AtomicU64::new(0));
            let found = groups.len();
            groups.truncate(limit);
            for group in &mut groups {
                group.copies.truncate(20);
            }
            json(&json!({ "scan": about(&tree), "groups_found": found, "groups": groups }))
        })
        .await
    }

    #[tool(
        description = "Things that are usually safe to remove or worth a look: build folders, dependencies, simulators, old installers and caches. It only lists them; the person removes them in the macmetry app.",
        title = "Cleanup suggestions",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn disk_cleanup(&self, Parameters(a): Parameters<Cleanup>) -> CallToolResult {
        self.on_disk(move |disk| {
            let tree = disk.tree(&folder(a.path, home())?)?;
            let mut suggestions = cleanup(&tree, &home(), now_secs());
            for s in &mut suggestions {
                s.items.truncate(20);
            }
            let explained: Vec<_> = suggestions
                .iter()
                .map(|s| {
                    let (title, what, comes_back) = s.rule.describe();
                    json!({ "title": title, "what": what, "comes_back": comes_back, "safe": s.safe, "bytes": s.size, "items": s.items })
                })
                .collect();
            json(&json!({ "scan": about(&tree), "suggestions": explained }))
        })
        .await
    }

    #[tool(
        description = "Which folders grew between the last two analyses the person ran in the macmetry app or with `macmetry disk scan`.",
        title = "What grew",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn disk_growth(&self, Parameters(a): Parameters<Growth>) -> CallToolResult {
        self.on_disk(move |disk| {
            let root = folder(a.path, "/".into())?;
            let none = "There are not two earlier analyses of that folder to compare.";
            if !disk.scans.exists() {
                return Err(none.into());
            }
            let growth = History::open_read_only(&disk.scans)
                .and_then(|h| h.growth(&root, 30))
                .map_err(|e| format!("Could not read the earlier analyses: {e}"))?;
            growth.ok_or_else(|| none.to_string()).and_then(|g| json(&g))
        })
        .await
    }

    #[tool(
        description = "Which processes are reading and writing the disk right now, and files they have open. Only the person's own processes: those of macOS need the full trace in the app.",
        title = "Disk activity",
        annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn disk_activity(&self, Parameters(a): Parameters<Activity>) -> CallToolResult {
        self.on_disk(move |_| {
            let seconds = a.seconds.unwrap_or(2);
            if !(1..=10).contains(&seconds) {
                return Err("seconds must be between 1 and 10.".into());
            }
            let mut collector = ProcessCollector::new();
            let started = Instant::now();
            std::thread::sleep(Duration::from_secs(seconds));
            let samples = collector.sample(started.elapsed().as_millis() as u64).map_err(|e| e.to_string())?;
            let mut processes = macmetry_sys::disk_activity::disk_processes(&samples);
            processes.truncate(20);
            for p in &mut processes {
                p.files.truncate(10);
            }
            json(&processes)
        })
        .await
    }
}
