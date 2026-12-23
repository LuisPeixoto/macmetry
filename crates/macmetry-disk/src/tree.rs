//! The result of a scan. Every folder is kept, but only the large files by name: the small ones are a total per folder
//! and are read again when the folder is opened, which keeps millions of files within a few hundred megabytes.

use crate::bulk::{self, Kind};
use crate::category::Category;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One file kept by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub name: Box<str>,
    pub size: u64,
    pub modified: i64,
    pub inode: u64,
    pub cloned: bool,
    pub dataless: bool,
    pub category: Category,
}

/// One folder of the tree. Ids are indices: a child always comes after its parent.
#[derive(Debug, Clone, Default)]
pub struct Folder {
    pub name: Box<str>,
    pub parent: u32,
    pub folders: Vec<u32>,
    pub files: Vec<FileEntry>,
    /// Bytes and number of the files not kept by name.
    pub small_size: u64,
    pub small_count: u64,
    /// Everything below, this folder's files included.
    pub size: u64,
    pub items: u64,
    /// The newest change below.
    pub modified: i64,
    pub inode: u64,
    /// macOS refused to list it.
    pub denied: bool,
    pub category: Category,
}

/// How much of the scanned volume is used, to show what the scan could not account for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VolumeSpace {
    pub total: u64,
    pub free: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Folder,
    File,
    /// Files too small to list here.
    Small,
    /// What the volume says is used and the scan did not find: the system, snapshots and folders without access.
    Unaccounted,
}

/// One line of an opened folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    /// The folder to open, for folders.
    pub id: Option<u32>,
    /// The full path; empty for the two totals.
    pub path: String,
    pub size: u64,
    pub items: u64,
    pub modified: i64,
    pub category: Category,
    pub cloned: bool,
    pub dataless: bool,
    pub denied: bool,
}

#[derive(Debug, Clone)]
pub struct Tree {
    pub root: PathBuf,
    /// The first folder is the root.
    pub folders: Vec<Folder>,
    /// Set when the root is a whole volume.
    pub volume: Option<VolumeSpace>,
    /// Folders macOS would not list.
    pub denied: u64,
    /// Files and folders seen.
    pub items: u64,
    pub scanned_at_ms: u64,
    pub took_ms: u64,
}

impl Tree {
    pub fn total(&self) -> u64 {
        self.folders.first().map_or(0, |f| f.size)
    }

    pub fn folder(&self, id: u32) -> Option<&Folder> {
        self.folders.get(id as usize)
    }

    pub fn path_of(&self, id: u32) -> Option<PathBuf> {
        let mut names = Vec::new();
        let mut at = id;
        while at != 0 {
            let folder = self.folder(at)?;
            names.push(folder.name.as_ref());
            at = folder.parent;
        }
        let mut path = self.root.clone();
        path.extend(names.into_iter().rev());
        Some(path)
    }

    /// The folder at `path`, when the scan has it.
    pub fn find(&self, path: &Path) -> Option<u32> {
        let rest = path.strip_prefix(&self.root).ok()?;
        let mut at = 0u32;
        for part in rest.components() {
            let name = part.as_os_str().to_str()?;
            at = *self.folder(at)?.folders.iter().find(|&&c| self.folders[c as usize].name.as_ref() == name)?;
        }
        Some(at)
    }

    /// The bytes the volume reports used that the scan did not find.
    pub fn unaccounted(&self) -> u64 {
        self.volume.map_or(0, |v| v.total.saturating_sub(v.free).saturating_sub(self.total()))
    }

    /// By how much the files add up to more than the volume reports used. Cloned files share blocks, and each is
    /// counted whole, so removing one of them may free nothing.
    pub fn shared(&self) -> u64 {
        self.volume.map_or(0, |v| self.total().saturating_sub(v.total.saturating_sub(v.free)))
    }

    /// What is inside a folder, biggest first. With `expand`, the small files are read from the disk and listed.
    pub fn list(&self, id: u32, expand: bool) -> Vec<Entry> {
        let (Some(folder), Some(path)) = (self.folder(id), self.path_of(id)) else { return Vec::new() };
        let entry = |name: &str, kind, id, size, items, modified, category| Entry {
            name: name.to_string(),
            kind,
            id,
            path: if matches!(kind, EntryKind::Folder | EntryKind::File) {
                path.join(name).display().to_string()
            } else {
                String::new()
            },
            size,
            items,
            modified,
            category,
            cloned: false,
            dataless: false,
            denied: false,
        };
        let mut out: Vec<Entry> = folder
            .folders
            .iter()
            .map(|&child| {
                let f = &self.folders[child as usize];
                let mut e = entry(&f.name, EntryKind::Folder, Some(child), f.size, f.items, f.modified, f.category);
                e.denied = f.denied;
                e
            })
            .collect();
        for f in &folder.files {
            let mut e = entry(&f.name, EntryKind::File, None, f.size, 1, f.modified, f.category);
            (e.cloned, e.dataless) = (f.cloned, f.dataless);
            out.push(e);
        }
        let (mut small_size, mut small_count) = (folder.small_size, folder.small_count);
        if expand && small_count > 0 {
            let kept: std::collections::HashSet<&str> = folder.files.iter().map(|f| f.name.as_ref()).collect();
            let found = bulk::read_folder(&path).unwrap_or_default();
            for m in found.into_iter().filter(|m| m.kind != Kind::Folder && !kept.contains(m.name.as_str())) {
                let category = Category::of_file(&m.name, folder.category);
                let mut e = entry(&m.name, EntryKind::File, None, m.allocated, 1, m.modified, category);
                (e.cloned, e.dataless) = (m.cloned, m.dataless);
                small_size = small_size.saturating_sub(m.allocated);
                small_count = small_count.saturating_sub(1);
                out.push(e);
            }
        }
        if small_count > 0 {
            out.push(entry("", EntryKind::Small, None, small_size, small_count, 0, folder.category));
        }
        if id == 0 && self.unaccounted() > 0 {
            out.push(entry("", EntryKind::Unaccounted, None, self.unaccounted(), 0, 0, Category::System));
        }
        out.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        out
    }
}
