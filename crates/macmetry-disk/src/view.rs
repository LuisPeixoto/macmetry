//! What the map draws, the search, and keeping the tree true after something is removed.

use crate::category::Category;
use crate::tree::{Entry, EntryKind, Tree};
use serde::Serialize;
use std::path::Path;

/// Parts smaller than this share of the opened folder are too small to see, and are drawn together. It is a share of
/// the whole map, not of their own folder, so a big folder of many middling files still shows them.
const SMALLEST: f64 = 0.0002;
/// The most parts of the opened folder, and of each folder below it.
const MOST: usize = 400;
const MOST_BELOW: usize = 120;

/// One piece of the map.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapNode {
    pub name: String,
    pub path: String,
    pub id: Option<u32>,
    pub kind: EntryKind,
    pub size: u64,
    pub category: Category,
    pub children: Vec<MapNode>,
}

/// A search hit: a folder or a large file whose name holds the text.
pub type Hit = Entry;

impl Tree {
    /// The opened folder and `depth` levels below it. Small parts are merged into one.
    pub fn map(&self, id: u32, depth: u8) -> Option<MapNode> {
        let folder = self.folder(id)?;
        let total = folder.size.max(1);
        let smallest = (total as f64 * SMALLEST) as u64;
        let name = folder.name.to_string();
        Some(MapNode {
            path: self.path_of(id)?.display().to_string(),
            name,
            id: Some(id),
            kind: EntryKind::Folder,
            size: folder.size,
            category: folder.category,
            children: self.map_children(id, depth, smallest, MOST),
        })
    }

    fn map_children(&self, id: u32, depth: u8, smallest: u64, most: usize) -> Vec<MapNode> {
        if depth == 0 {
            return Vec::new();
        }
        let entries = self.list(id, false);
        let (mut out, mut rest, mut merged) = (Vec::new(), 0u64, 0u64);
        for e in entries {
            let keep = e.kind != EntryKind::Small && e.size >= smallest.max(1) && out.len() < most;
            if !keep {
                rest += e.size;
                merged += e.items.max(1);
                continue;
            }
            let children =
                e.id.map_or_else(Vec::new, |child| self.map_children(child, depth - 1, smallest, MOST_BELOW));
            out.push(MapNode {
                name: e.name,
                path: e.path,
                id: e.id,
                kind: e.kind,
                size: e.size,
                category: e.category,
                children,
            });
        }
        if rest > 0 {
            out.push(MapNode {
                name: merged.to_string(),
                path: String::new(),
                // The folder that holds them, to list them one by one.
                id: Some(id),
                kind: EntryKind::Small,
                size: rest,
                category: self.folder(id).map_or(Category::Other, |f| f.category),
                children: Vec::new(),
            });
        }
        out
    }

    /// Folders and large files whose name holds `text`, biggest first. Case is ignored.
    pub fn search(&self, text: &str, limit: usize) -> Vec<Hit> {
        let needle = text.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let matches = |name: &str| name.to_lowercase().contains(&needle);
        // Only the sizes and places are collected first, so a common word does not build millions of paths.
        let mut found: Vec<(u64, u32, Option<usize>)> = Vec::new();
        let mut stack = vec![0u32];
        while let Some(id) = stack.pop() {
            let Some(folder) = self.folder(id) else { continue };
            if id != 0 && matches(&folder.name) {
                found.push((folder.size, id, None));
            }
            found.extend(
                folder.files.iter().enumerate().filter(|(_, f)| matches(&f.name)).map(|(i, f)| (f.size, id, Some(i))),
            );
            stack.extend(&folder.folders);
        }
        found.sort_by_key(|f| std::cmp::Reverse(f.0));
        found.truncate(limit);
        found
            .into_iter()
            .filter_map(|(_, id, file)| {
                let parent = if file.is_some() { id } else { self.folder(id)?.parent };
                let name = match file {
                    Some(i) => self.folder(id)?.files[i].name.to_string(),
                    None => self.folder(id)?.name.to_string(),
                };
                self.list(parent, false).into_iter().find(|e| e.name == name && e.id == file.is_none().then_some(id))
            })
            .collect()
    }

    /// Takes a removed file or folder out of the tree, so the totals stay true without scanning again.
    pub fn forget(&mut self, path: &Path) {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { return };
        let Some(parent_id) = self.find(parent) else { return };
        let (size, items);
        if let Some(child) = self.find(path) {
            let folder = &self.folders[child as usize];
            (size, items) = (folder.size, folder.items + 1);
            self.folders[parent_id as usize].folders.retain(|&c| c != child);
            // Lists that walk every folder must not find what is gone.
            let mut stack = vec![child];
            while let Some(id) = stack.pop() {
                let folder = &mut self.folders[id as usize];
                stack.append(&mut folder.folders);
                folder.files.clear();
                (folder.size, folder.small_size, folder.small_count) = (0, 0, 0);
            }
        } else if let Some(at) = self.folders[parent_id as usize].files.iter().position(|f| f.name.as_ref() == name) {
            (size, items) = (self.folders[parent_id as usize].files.remove(at).size, 1);
        } else {
            return;
        }
        let mut at = parent_id;
        loop {
            let folder = &mut self.folders[at as usize];
            folder.size = folder.size.saturating_sub(size);
            folder.items = folder.items.saturating_sub(items);
            if at == 0 {
                break;
            }
            at = folder.parent;
        }
    }
}
