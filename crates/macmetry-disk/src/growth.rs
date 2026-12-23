//! What grew since an earlier scan. Only large folders are kept, in their own database, `scans.sqlite`: it holds folder
//! names, so it can be turned off and erased.

use crate::tree::Tree;
use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// Folders smaller than this are not remembered.
const MIN_FOLDER: u64 = 100_000_000;
/// Scans kept for each root.
const KEEP: i64 = 20;
/// Changes smaller than this are not reported.
const NOTABLE: u64 = 50_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrownFolder {
    pub path: String,
    /// Negative when it shrank.
    pub change: i64,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Growth {
    pub since_ms: u64,
    pub total_change: i64,
    pub folders: Vec<GrownFolder>,
}

pub struct History(Connection);

impl History {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS scans (id INTEGER PRIMARY KEY, root TEXT NOT NULL, at_ms INTEGER NOT NULL, total INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS folders (scan INTEGER NOT NULL REFERENCES scans(id) ON DELETE CASCADE, path TEXT NOT NULL, size INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS folders_scan ON folders(scan);",
        )?;
        Ok(Self(db))
    }

    /// For the command line and the MCP server, which only read.
    pub fn open_read_only(path: &Path) -> rusqlite::Result<Self> {
        Ok(Self(Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?))
    }

    pub fn record(&mut self, tree: &Tree) -> rusqlite::Result<()> {
        let root = tree.root.display().to_string();
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT INTO scans (root, at_ms, total) VALUES (?1, ?2, ?3)",
            params![root, tree.scanned_at_ms as i64, tree.total() as i64],
        )?;
        let scan = tx.last_insert_rowid();
        {
            let mut insert = tx.prepare("INSERT INTO folders (scan, path, size) VALUES (?1, ?2, ?3)")?;
            for (id, folder) in tree.folders.iter().enumerate().skip(1) {
                if folder.size >= MIN_FOLDER
                    && let Some(path) = tree.path_of(id as u32)
                {
                    insert.execute(params![scan, path.display().to_string(), folder.size as i64])?;
                }
            }
        }
        tx.execute(
            "DELETE FROM scans WHERE root = ?1 AND id NOT IN (SELECT id FROM scans WHERE root = ?1 ORDER BY at_ms DESC LIMIT ?2)",
            params![root, KEEP],
        )?;
        tx.commit()
    }

    fn folders(&self, scan: i64) -> rusqlite::Result<HashMap<String, u64>> {
        let mut query = self.0.prepare("SELECT path, size FROM folders WHERE scan = ?1")?;
        let rows = query.query_map([scan], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)))?;
        rows.collect()
    }

    /// The latest scan of `root` against the one before it.
    pub fn growth(&self, root: &Path, limit: usize) -> rusqlite::Result<Option<Growth>> {
        let mut query =
            self.0.prepare("SELECT id, at_ms, total FROM scans WHERE root = ?1 ORDER BY at_ms DESC LIMIT 2")?;
        let scans: Vec<(i64, i64, i64)> = query
            .query_map([root.display().to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let [(new, _, new_total), (old, old_at, old_total)] = scans[..] else { return Ok(None) };
        let (now, before) = (self.folders(new)?, self.folders(old)?);
        let mut changes: HashMap<&str, (i64, u64)> = HashMap::new();
        for (path, &size) in &now {
            changes.insert(path, (size as i64 - before.get(path).copied().unwrap_or(0) as i64, size));
        }
        for (path, &size) in &before {
            changes.entry(path).or_insert((-(size as i64), 0));
        }
        // A folder whose change is mostly one of its folders says nothing the child does not.
        let explained: std::collections::HashSet<&str> = changes
            .iter()
            .filter_map(|(path, &(change, _))| {
                let parent = path.rsplit_once('/')?.0;
                let &(above, _) = changes.get(parent)?;
                (change.signum() == above.signum() && change.unsigned_abs() * 5 >= above.unsigned_abs() * 4)
                    .then_some(parent)
            })
            .collect();
        let mut folders: Vec<GrownFolder> = changes
            .iter()
            .filter(|(path, (change, _))| change.unsigned_abs() >= NOTABLE && !explained.contains(*path))
            .map(|(path, &(change, size))| GrownFolder { path: (*path).to_string(), change, size })
            .collect();
        folders.sort_by(|a, b| b.change.cmp(&a.change).then_with(|| a.path.cmp(&b.path)));
        folders.truncate(limit);
        Ok(Some(Growth { since_ms: old_at as u64, total_change: new_total - old_total, folders }))
    }

    pub fn clear(&self) -> rusqlite::Result<()> {
        self.0.execute_batch("DELETE FROM scans; VACUUM;")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Folder;

    fn tree(at: u64, sizes: [u64; 3]) -> Tree {
        let folder = |name: &str, parent, size| Folder { name: name.into(), parent, size, ..Folder::default() };
        Tree {
            root: "/r".into(),
            folders: vec![folder("/r", 0, sizes[0]), folder("a", 0, sizes[1]), folder("b", 1, sizes[2])],
            volume: None,
            denied: 0,
            items: 0,
            scanned_at_ms: at,
            took_ms: 0,
        }
    }

    #[test]
    fn reports_the_deepest_folder_that_explains_the_growth() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("scans.sqlite");
        let mut history = History::open(&file).unwrap();
        history.record(&tree(1, [500_000_000, 400_000_000, 300_000_000])).unwrap();
        assert!(history.growth(Path::new("/r"), 10).unwrap().is_none(), "one scan has nothing to compare");
        history.record(&tree(2, [900_000_000, 800_000_000, 700_000_000])).unwrap();
        let growth = History::open_read_only(&file).unwrap().growth(Path::new("/r"), 10).unwrap().unwrap();
        assert_eq!((growth.since_ms, growth.total_change), (1, 400_000_000));
        assert_eq!(growth.folders, [GrownFolder { path: "/r/a/b".into(), change: 400_000_000, size: 700_000_000 }]);
        history.clear().unwrap();
        assert!(history.growth(Path::new("/r"), 10).unwrap().is_none());
    }

    #[test]
    fn only_so_many_scans_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let mut history = History::open(&dir.path().join("s")).unwrap();
        for at in 0..30 {
            history.record(&tree(at, [1, 1, 1])).unwrap();
        }
        let count: i64 = history.0.query_row("SELECT COUNT(*) FROM scans", [], |r| r.get(0)).unwrap();
        assert_eq!(count, KEEP);
    }
}
