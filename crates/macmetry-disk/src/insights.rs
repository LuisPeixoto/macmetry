//! Questions about a scan: the largest and the oldest files, what can be cleaned up, and which files are identical.

use crate::category::Category;
use crate::tree::Tree;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const DAY: i64 = 86_400;
const CHUNK: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(default)]
pub struct FileFilter {
    pub category: Option<Category>,
    pub min_size: u64,
    /// Only files not changed for this many days. macOS does not record reliably when a file was last opened.
    pub older_than_days: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileHit {
    pub path: String,
    pub size: u64,
    pub modified: i64,
    pub category: Category,
    pub cloned: bool,
}

/// The biggest files that match, biggest first. Only files the scan kept by name (1 MB and more by default).
pub fn files(tree: &Tree, filter: FileFilter, now: i64, limit: usize) -> Vec<FileHit> {
    let newest = filter.older_than_days.map(|d| now - i64::from(d) * DAY);
    let mut hits: Vec<(u32, usize, u64)> = Vec::new();
    for (id, folder) in tree.folders.iter().enumerate() {
        for (i, f) in folder.files.iter().enumerate() {
            if f.size >= filter.min_size
                && filter.category.is_none_or(|c| c == f.category)
                && newest.is_none_or(|n| f.modified <= n)
            {
                hits.push((id as u32, i, f.size));
            }
        }
    }
    hits.sort_by_key(|h| std::cmp::Reverse(h.2));
    hits.truncate(limit);
    hits.into_iter()
        .filter_map(|(id, i, size)| {
            let f = &tree.folder(id)?.files[i];
            Some(FileHit {
                path: tree.path_of(id)?.join(f.name.as_ref()).display().to_string(),
                size,
                modified: f.modified,
                category: f.category,
                cloned: f.cloned,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    RustTarget,
    NodeModules,
    DerivedData,
    Simulators,
    OldInstallers,
    AppCaches,
}

impl Rule {
    pub const ALL: [Rule; 6] = [
        Self::RustTarget,
        Self::NodeModules,
        Self::DerivedData,
        Self::Simulators,
        Self::OldInstallers,
        Self::AppCaches,
    ];

    /// True when removing loses nothing that cannot be made again.
    pub fn safe(self) -> bool {
        matches!(self, Self::RustTarget | Self::NodeModules | Self::DerivedData)
    }

    pub fn describe(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::RustTarget => ("Rust build output", "Folders named target next to a Cargo.toml", "cargo build"),
            Self::NodeModules => ("node_modules", "Dependencies next to a package.json", "npm install"),
            Self::DerivedData => ("Xcode DerivedData", "Intermediate build files", "the next build"),
            Self::Simulators => {
                ("Unused simulators", "Not used for 90 days, with their apps and data", "create them again in Xcode")
            }
            Self::OldInstallers => {
                ("Old installers", ".dmg and .pkg in Downloads older than 30 days", "download again")
            }
            Self::AppCaches => ("App caches", "Folders in ~/Library/Caches", "apps make them again; quit them first"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub path: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggestion {
    pub rule: Rule,
    pub safe: bool,
    pub size: u64,
    pub items: Vec<Found>,
}

/// The smallest thing worth suggesting.
const WORTH: u64 = 10_000_000;

/// What can be cleaned up. Nothing is selected for the person, and each rule checks its context first: a folder named
/// `target` is only build output when a `Cargo.toml` sits next to it.
pub fn cleanup(tree: &Tree, home: &Path, now: i64) -> Vec<Suggestion> {
    let mut found: HashMap<Rule, Vec<Found>> = HashMap::new();
    let library = home.join("Library");
    let derived = library.join("Developer/Xcode/DerivedData");
    let devices = library.join("Developer/CoreSimulator/Devices");
    let caches = library.join("Caches");
    let downloads = home.join("Downloads");
    let mut stack = vec![0u32];
    while let Some(id) = stack.pop() {
        let (Some(folder), Some(path)) = (tree.folder(id), tree.path_of(id)) else { continue };
        if folder.size < WORTH {
            continue;
        }
        let mut add = |rule: Rule, path: &Path, size: u64| {
            found.entry(rule).or_default().push(Found { path: path.display().to_string(), size });
        };
        let sibling = |name: &str| path.parent().is_some_and(|p| p.join(name).is_file());
        let inside_home = path.starts_with(home) && !path.starts_with(&library);
        let rule = if path == derived {
            Some(Rule::DerivedData)
        } else if path.parent() == Some(&devices) && folder.modified <= now - 90 * DAY {
            Some(Rule::Simulators)
        } else if path.parent() == Some(&caches) {
            Some(Rule::AppCaches)
        } else if inside_home && folder.name.as_ref() == "target" && sibling("Cargo.toml") {
            Some(Rule::RustTarget)
        } else if inside_home && folder.name.as_ref() == "node_modules" && sibling("package.json") {
            Some(Rule::NodeModules)
        } else {
            None
        };
        if let Some(rule) = rule {
            add(rule, &path, folder.size);
            continue;
        }
        if path == downloads {
            for f in &folder.files {
                let installer = f.name.ends_with(".dmg") || f.name.ends_with(".pkg");
                if installer && f.modified <= now - 30 * DAY && f.size >= WORTH {
                    add(Rule::OldInstallers, &path.join(f.name.as_ref()), f.size);
                }
            }
        }
        stack.extend(&folder.folders);
    }
    let mut out: Vec<Suggestion> = found
        .into_iter()
        .map(|(rule, mut items)| {
            items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
            Suggestion { rule, safe: rule.safe(), size: items.iter().map(|i| i.size).sum(), items }
        })
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.size));
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Copy {
    pub path: String,
    pub cloned: bool,
    pub modified: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DuplicateGroup {
    /// The size of each copy.
    pub size: u64,
    pub copies: Vec<Copy>,
}

fn fingerprint(path: &Path, whole: bool, cancel: &AtomicBool, read: &AtomicU64) -> Option<u64> {
    let mut file = File::open(path).ok()?;
    let mut hasher = DefaultHasher::new();
    let mut buf = vec![0u8; CHUNK];
    let length = file.metadata().ok()?.len();
    hasher.write_u64(length);
    let mut eat = |file: &mut File, hasher: &mut DefaultHasher| -> Option<usize> {
        let n = file.read(&mut buf).ok()?;
        read.fetch_add(n as u64, Ordering::Relaxed);
        hasher.write(&buf[..n]);
        Some(n)
    };
    if whole {
        while !cancel.load(Ordering::Relaxed) {
            if eat(&mut file, &mut hasher)? == 0 {
                return Some(hasher.finish());
            }
        }
        None
    } else {
        eat(&mut file, &mut hasher)?;
        if length > 2 * CHUNK as u64 {
            file.seek(SeekFrom::End(-(CHUNK as i64))).ok()?;
            eat(&mut file, &mut hasher)?;
        }
        Some(hasher.finish())
    }
}

/// Whether two files hold the same bytes.
pub fn same_content(a: &Path, b: &Path) -> bool {
    let (Ok(mut a), Ok(mut b)) = (File::open(a), File::open(b)) else { return false };
    let (Ok(x), Ok(y)) = (a.metadata(), b.metadata()) else { return false };
    if x.len() != y.len() {
        return false;
    }
    let (mut left, mut right) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    loop {
        let Ok(n) = a.read(&mut left) else { return false };
        if n == 0 {
            return true;
        }
        if b.read_exact(&mut right[..n]).is_err() || left[..n] != right[..n] {
            return false;
        }
    }
}

fn split<K: std::hash::Hash + Eq>(
    files: Vec<(PathBuf, Copy)>,
    key: impl Fn(&Path) -> Option<K>,
) -> Vec<Vec<(PathBuf, Copy)>> {
    let mut groups: HashMap<K, Vec<(PathBuf, Copy)>> = HashMap::new();
    for file in files {
        if let Some(k) = key(&file.0) {
            groups.entry(k).or_default().push(file);
        }
    }
    groups.into_values().filter(|g| g.len() > 1).collect()
}

/// Identical files of at least `min_size`. Files are compared by size, then by their ends, then whole, then byte by
/// byte. Files kept only in iCloud are skipped, so nothing is downloaded, as are applications, caches and `~/Library`.
pub fn duplicates(
    tree: &Tree,
    home: &Path,
    min_size: u64,
    cancel: &AtomicBool,
    read: &AtomicU64,
) -> Vec<DuplicateGroup> {
    let library = home.join("Library");
    let mut by_size: HashMap<u64, Vec<(PathBuf, Copy)>> = HashMap::new();
    for (id, folder) in tree.folders.iter().enumerate() {
        let wanted = |c: Category| !matches!(c, Category::Apps | Category::Caches | Category::System);
        if folder.files.is_empty() {
            continue;
        }
        let Some(path) = tree.path_of(id as u32) else { continue };
        if path.starts_with(&library)
            || path.components().any(|c| c.as_os_str().to_string_lossy().ends_with(".photoslibrary"))
        {
            continue;
        }
        for f in folder.files.iter().filter(|f| f.size >= min_size && !f.dataless && wanted(f.category)) {
            let full = path.join(f.name.as_ref());
            let Ok(meta) = full.symlink_metadata() else { continue };
            if meta.is_file() && meta.len() > 0 {
                let copy = Copy { path: full.display().to_string(), cloned: f.cloned, modified: f.modified };
                by_size.entry(meta.len()).or_default().push((full, copy));
            }
        }
    }
    let mut out = Vec::new();
    for (size, same_size) in by_size.into_iter().filter(|(_, g)| g.len() > 1) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        for ends in split(same_size, |p| fingerprint(p, false, cancel, read)) {
            for mut group in split(ends, |p| fingerprint(p, true, cancel, read)) {
                let Some(first) = group.first().map(|g| g.0.clone()) else { continue };
                group.retain(|(p, _)| *p == first || same_content(&first, p));
                if group.len() > 1 {
                    let mut copies: Vec<Copy> = group.into_iter().map(|g| g.1).collect();
                    // The oldest is the one suggested to keep.
                    copies.sort_by(|a, b| a.modified.cmp(&b.modified).then_with(|| a.path.cmp(&b.path)));
                    out.push(DuplicateGroup { size, copies });
                }
            }
        }
    }
    out.sort_by_key(|g| std::cmp::Reverse(g.size * (g.copies.len() as u64 - 1)));
    out.truncate(500);
    out
}

/// Before duplicates are removed: every group keeps a copy, and each selected one is still identical to a kept one.
pub fn check_duplicates(groups: &[DuplicateGroup], selected: &[String]) -> Result<(), String> {
    for group in groups {
        let (chosen, kept): (Vec<&Copy>, Vec<&Copy>) = group.copies.iter().partition(|c| selected.contains(&c.path));
        if chosen.is_empty() {
            continue;
        }
        let Some(keeper) = kept.iter().find(|c| Path::new(&c.path).is_file()) else {
            return Err("Every group of duplicates must keep one copy.".into());
        };
        if let Some(changed) = chosen.iter().find(|c| !same_content(Path::new(&keeper.path), Path::new(&c.path))) {
            return Err(format!("{} is no longer identical to the copy being kept.", changed.path));
        }
    }
    Ok(())
}
