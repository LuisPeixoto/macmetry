//! Walks a folder or a volume with a few threads.

use crate::bulk::{self, Kind};
use crate::category::Category;
use crate::tree::{FileEntry, Folder, Tree, VolumeSpace};
use std::collections::HashSet;
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The most folders one scan holds: a bound on memory far above any real Mac.
const MAX_FOLDERS: usize = 6_000_000;

#[derive(Debug, Clone, Copy)]
pub struct ScanOptions {
    pub threads: usize,
    /// Files at least this big are kept by name.
    pub large_file: u64,
}

impl Default for ScanOptions {
    fn default() -> Self {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
        Self { threads, large_file: 1_000_000 }
    }
}

/// How far a scan has got. Read it from another thread.
#[derive(Debug, Default)]
pub struct Progress {
    pub items: AtomicU64,
    pub bytes: AtomicU64,
    current: Mutex<String>,
}

impl Progress {
    /// A folder being read right now.
    pub fn current(&self) -> String {
        lock(&self.current).clone()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error("The scan was cancelled.")]
    Cancelled,
    #[error("Could not read {path}: {reason}")]
    Root { path: String, reason: String },
    #[error("There are too many folders to scan. Choose a smaller folder.")]
    TooLarge,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Folders waiting to be read, and how many threads are reading one.
struct Queue {
    jobs: Vec<(u32, PathBuf)>,
    busy: usize,
}

struct Shared<'a> {
    queue: Mutex<Queue>,
    wake: Condvar,
    folders: Mutex<Vec<Folder>>,
    /// Files with several names, so each is counted once.
    links: Mutex<HashSet<(u32, u64)>>,
    denied: AtomicU64,
    full: AtomicBool,
    devices: Vec<u32>,
    skip: Vec<PathBuf>,
    options: ScanOptions,
    progress: &'a Progress,
    cancel: &'a AtomicBool,
}

impl Shared<'_> {
    fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.full.load(Ordering::Relaxed)
    }

    fn work(&self) {
        loop {
            let job = {
                let mut queue = lock(&self.queue);
                loop {
                    if self.stopped() {
                        self.wake.notify_all();
                        return;
                    }
                    if let Some(job) = queue.jobs.pop() {
                        queue.busy += 1;
                        break job;
                    }
                    if queue.busy == 0 {
                        self.wake.notify_all();
                        return;
                    }
                    queue = self.wake.wait(queue).unwrap_or_else(PoisonError::into_inner);
                }
            };
            let children = self.read(job.0, &job.1);
            let mut queue = lock(&self.queue);
            queue.jobs.extend(children);
            queue.busy -= 1;
            self.wake.notify_all();
        }
    }

    /// Reads one folder into the tree and returns the folders found in it.
    fn read(&self, id: u32, path: &Path) -> Vec<(u32, PathBuf)> {
        let entries = match bulk::read_folder(path) {
            Ok(entries) => entries,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(libc::EPERM) {
                    self.denied.fetch_add(1, Ordering::Relaxed);
                    lock(&self.folders)[id as usize].denied = true;
                }
                return Vec::new();
            }
        };
        let category = lock(&self.folders)[id as usize].category;
        let text = path.display().to_string();
        let (mut files, mut small_size, mut small_count, mut own, mut newest) = (Vec::new(), 0, 0, 0u64, 0);
        let mut subfolders = Vec::new();
        for m in entries {
            if m.error {
                continue;
            }
            newest = newest.max(m.modified);
            if m.kind == Kind::Folder {
                let child = path.join(&m.name);
                if m.mount_point || !self.devices.contains(&m.dev) || self.skip.contains(&child) {
                    continue;
                }
                subfolders.push((m, child));
                continue;
            }
            let shared = m.links > 1 && !lock(&self.links).insert((m.dev, m.inode));
            let size = if shared { 0 } else { m.allocated };
            own += size;
            if size >= self.options.large_file {
                files.push(FileEntry {
                    category: Category::of_file(&m.name, category),
                    name: m.name.into(),
                    size,
                    modified: m.modified,
                    inode: m.inode,
                    cloned: m.cloned,
                    dataless: m.dataless,
                });
            } else {
                small_size += size;
                small_count += 1;
            }
        }
        let count = files.len() as u64 + small_count + subfolders.len() as u64;
        self.progress.items.fetch_add(count, Ordering::Relaxed);
        self.progress.bytes.fetch_add(own, Ordering::Relaxed);
        if let Ok(mut current) = self.progress.current.try_lock() {
            current.clone_from(&text);
        }

        let mut folders = lock(&self.folders);
        if folders.len() + subfolders.len() > MAX_FOLDERS {
            self.full.store(true, Ordering::Relaxed);
            return Vec::new();
        }
        let mut jobs = Vec::with_capacity(subfolders.len());
        let mut ids = Vec::with_capacity(subfolders.len());
        for (m, child) in subfolders {
            let child_id = folders.len() as u32;
            folders.push(Folder {
                category: Category::of_folder(&m.name, &child.display().to_string(), category),
                name: m.name.into(),
                parent: id,
                modified: m.modified,
                inode: m.inode,
                ..Folder::default()
            });
            ids.push(child_id);
            jobs.push((child_id, child));
        }
        let folder = &mut folders[id as usize];
        folder.folders = ids;
        folder.files = files;
        folder.small_size = small_size;
        folder.small_count = small_count;
        folder.size = own;
        folder.items = count;
        folder.modified = folder.modified.max(newest);
        jobs
    }
}

/// Adds every folder into its parent. A child always has a higher index, so one pass from the end is enough.
fn add_up(folders: &mut [Folder]) {
    for id in (1..folders.len()).rev() {
        let (parent, size, items, modified) = {
            let f = &folders[id];
            (f.parent as usize, f.size, f.items, f.modified)
        };
        let p = &mut folders[parent];
        p.size += size;
        p.items += items;
        p.modified = p.modified.max(modified);
    }
}

fn volume_space(path: &Path) -> Option<VolumeSpace> {
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: a zeroed `statfs` is valid, `c` is NUL-terminated and `s` is writable.
    let s = unsafe {
        let mut s: libc::statfs = std::mem::zeroed();
        (libc::statfs(c.as_ptr(), &mut s) == 0).then_some(s)
    }?;
    let block = u64::from(s.f_bsize);
    Some(VolumeSpace { total: s.f_blocks * block, free: s.f_bfree * block })
}

/// Scans `root`. A scan of `/` also covers the Data volume, which macOS shows inside it, and never counts it twice.
/// Other mounted volumes and symbolic links are left alone.
pub fn scan(root: &Path, options: ScanOptions, progress: &Progress, cancel: &AtomicBool) -> Result<Tree, ScanError> {
    let started = Instant::now();
    let fail = |reason: String| ScanError::Root { path: root.display().to_string(), reason };
    let root = root.canonicalize().map_err(|e| fail(e.to_string()))?;
    let meta = root.metadata().map_err(|e| fail(e.to_string()))?;
    if !meta.is_dir() {
        return Err(fail("it is not a folder".into()));
    }
    bulk::read_folder(&root).map_err(|e| fail(e.to_string()))?;

    let mut devices = vec![meta.dev() as u32];
    let mut skip = Vec::new();
    let startup = root == Path::new("/");
    if startup {
        if let Ok(data) = Path::new("/System/Volumes/Data").metadata() {
            devices.push(data.dev() as u32);
        }
        // The Data volume is reached through the firmlinks; its own mount point would count it again.
        skip.push(PathBuf::from("/System/Volumes"));
    }
    let is_volume =
        startup || root.parent().and_then(|p| p.metadata().ok()).is_some_and(|parent| parent.dev() != meta.dev());

    let first = Folder {
        name: root.display().to_string().into(),
        category: Category::Other,
        inode: meta.ino(),
        ..Folder::default()
    };
    let shared = Shared {
        queue: Mutex::new(Queue { jobs: vec![(0, root.clone())], busy: 0 }),
        wake: Condvar::new(),
        folders: Mutex::new(vec![first]),
        links: Mutex::default(),
        denied: AtomicU64::new(0),
        full: AtomicBool::new(false),
        devices,
        skip,
        options,
        progress,
        cancel,
    };
    std::thread::scope(|scope| {
        for _ in 0..options.threads.max(1) {
            scope.spawn(|| shared.work());
        }
    });
    if cancel.load(Ordering::Relaxed) {
        return Err(ScanError::Cancelled);
    }
    if shared.full.load(Ordering::Relaxed) {
        return Err(ScanError::TooLarge);
    }
    let mut folders = std::mem::take(&mut *lock(&shared.folders));
    add_up(&mut folders);
    Ok(Tree {
        volume: if is_volume { volume_space(&root) } else { None },
        root,
        items: progress.items.load(Ordering::Relaxed),
        denied: shared.denied.load(Ordering::Relaxed),
        folders,
        scanned_at_ms: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        took_ms: started.elapsed().as_millis() as u64,
    })
}
