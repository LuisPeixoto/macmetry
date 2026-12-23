//! `macmetry disk`: what fills a disk and who is using it. Nothing here changes a file.

use crate::args::DiskCommand;
use anyhow::{Context, Result};
use macmetry_core::DiskProcess;
use macmetry_core::units::{format_disk, format_rate};
use macmetry_disk::{
    DuplicateGroup, Entry, EntryKind, FileFilter, FileHit, Growth, History, Progress, ScanOptions, Suggestion, Tree,
    cleanup, duplicates, files, scan,
};
use std::fmt::Write as _;
use std::io::{IsTerminal, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn home() -> Result<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).context("HOME is not set")
}

fn print_json(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

/// Scans, showing how far it has got on the terminal (never in the output).
fn scan_with_progress(path: &Path) -> Result<Tree> {
    let progress = Progress::default();
    let done = AtomicBool::new(false);
    let cancel = AtomicBool::new(false);
    let show = std::io::stderr().is_terminal();
    let tree = std::thread::scope(|scope| {
        scope.spawn(|| {
            while show && !done.load(Ordering::Relaxed) {
                let items = progress.items.load(Ordering::Relaxed);
                let size = format_disk(progress.bytes.load(Ordering::Relaxed));
                eprint!("\r\x1b[K  {items} items, {size}");
                let _ = std::io::stderr().flush();
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        let tree = scan(path, ScanOptions::default(), &progress, &cancel);
        done.store(true, Ordering::Relaxed);
        tree
    })?;
    if show {
        eprint!("\r\x1b[K");
    }
    if tree.denied > 0 {
        eprintln!("{} folders could not be read. Full Disk Access for your terminal shows them.", tree.denied);
    }
    Ok(tree)
}

fn render_entries(tree: &Tree, entries: &[Entry]) -> String {
    let mut out = format!("{}  {}\n", format_disk(tree.total()), tree.root.display());
    for e in entries {
        let name = match e.kind {
            EntryKind::Folder => format!("{}/", e.name),
            EntryKind::File => e.name.clone(),
            EntryKind::Small => format!("({} smaller files)", e.items),
            EntryKind::Unaccounted => "(system, snapshots and folders without access)".into(),
        };
        let _ = writeln!(out, "  {:>10}  {name}", format_disk(e.size));
    }
    if tree.shared() > 0 {
        let _ = writeln!(
            out,
            "Cloned files share blocks: the files add up to {} more than the volume uses.",
            format_disk(tree.shared())
        );
    }
    out
}

fn render_files(hits: &[FileHit]) -> String {
    let mut out = String::new();
    for f in hits {
        let _ = writeln!(out, "  {:>10}  {:<9}  {}", format_disk(f.size), f.category.key(), f.path);
    }
    if hits.is_empty() {
        out.push_str("No file matches.\n");
    }
    out
}

fn render_duplicates(groups: &[DuplicateGroup]) -> String {
    let mut out = String::new();
    for g in groups {
        let _ = writeln!(out, "{} copies of {}", g.copies.len(), format_disk(g.size));
        for c in &g.copies {
            let note = if c.cloned { "  (clone: removing it may free nothing)" } else { "" };
            let _ = writeln!(out, "    {}{note}", c.path);
        }
    }
    if groups.is_empty() {
        out.push_str("No identical files.\n");
    }
    out
}

fn render_cleanup(found: &[Suggestion]) -> String {
    let mut out = String::new();
    for s in found {
        let (title, what, back) = s.rule.describe();
        let risk = if s.safe { "safe" } else { "review" };
        let _ = writeln!(out, "{:>10}  {title} [{risk}]", format_disk(s.size));
        let _ = writeln!(out, "            {what}. Comes back with: {back}.");
        for item in s.items.iter().take(5) {
            let _ = writeln!(out, "            {:>10}  {}", format_disk(item.size), item.path);
        }
    }
    if found.is_empty() {
        out.push_str("Nothing to suggest.\n");
    }
    out
}

fn render_growth(growth: Option<&Growth>) -> String {
    let Some(growth) = growth else {
        return "Two scans are needed. Scan in the app now and again later.\n".into();
    };
    let signed = |v: i64| format!("{}{}", if v < 0 { "-" } else { "+" }, format_disk(v.unsigned_abs()));
    let mut out = format!("{} in total\n", signed(growth.total_change));
    for f in &growth.folders {
        let _ = writeln!(out, "  {:>11}  {}", signed(f.change), f.path);
    }
    out
}

fn render_activity(processes: &[DiskProcess]) -> String {
    let mut out = String::new();
    for p in processes {
        let _ = writeln!(out, "{}  ({}, pid {})", p.title, p.name, p.pid);
        let _ = writeln!(out, "    read {}   write {}", format_rate(p.read_bps), format_rate(p.write_bps));
        for f in p.files.iter().take(5) {
            let _ = writeln!(out, "    open {f}");
        }
    }
    if processes.is_empty() {
        out.push_str("None of your processes is reading or writing right now.\n");
    }
    out
}

pub fn run_disk(command: DiskCommand) -> Result<()> {
    match command {
        DiskCommand::Scan { path, limit, json } => {
            let tree = scan_with_progress(&path)?;
            let mut entries = tree.list(0, false);
            entries.truncate(limit as usize);
            if json {
                print_json(&serde_json::json!({
                    "root": tree.root, "total": tree.total(), "items": tree.items, "denied": tree.denied,
                    "unaccounted": tree.unaccounted(), "shared": tree.shared(), "entries": entries,
                }))
            } else {
                print!("{}", render_entries(&tree, &entries));
                Ok(())
            }
        }
        DiskCommand::Largest { path, limit, min_mb, older_than, category, json } => {
            let tree = scan_with_progress(&path.map_or_else(home, Ok)?)?;
            let filter =
                FileFilter { category, min_size: min_mb.saturating_mul(1_000_000), older_than_days: older_than };
            let hits = files(&tree, filter, now(), limit as usize);
            if json {
                print_json(&hits)
            } else {
                print!("{}", render_files(&hits));
                Ok(())
            }
        }
        DiskCommand::Duplicates { path, min_mb, json } => {
            let tree = scan_with_progress(&path.map_or_else(home, Ok)?)?;
            let (cancel, read) = (AtomicBool::new(false), AtomicU64::new(0));
            let groups = duplicates(&tree, &home()?, min_mb.saturating_mul(1_000_000), &cancel, &read);
            if json {
                print_json(&groups)
            } else {
                print!("{}", render_duplicates(&groups));
                Ok(())
            }
        }
        DiskCommand::Cleanup { json } => {
            let home = home()?.canonicalize()?;
            let tree = scan_with_progress(&home)?;
            let found = cleanup(&tree, &home, now());
            if json {
                print_json(&found)
            } else {
                print!("{}", render_cleanup(&found));
                Ok(())
            }
        }
        DiskCommand::Growth { path, json } => {
            let database = macmetry_store::scans_path();
            let growth = if database.exists() {
                let root = path.canonicalize().context("That folder does not exist")?;
                History::open_read_only(&database)?.growth(&root, 30)?
            } else {
                None
            };
            if json {
                print_json(&growth)
            } else {
                print!("{}", render_growth(growth.as_ref()));
                Ok(())
            }
        }
        DiskCommand::Activity { seconds, json } => {
            let mut collector = macmetry_sys::process::ProcessCollector::new();
            std::thread::sleep(Duration::from_secs(seconds));
            let samples = collector.sample(seconds * 1000).context("Could not read the processes")?;
            let processes = macmetry_sys::disk_activity::disk_processes(&samples);
            if json {
                print_json(&processes)
            } else {
                print!("{}", render_activity(&processes));
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_results_say_so() {
        assert!(render_files(&[]).contains("No file"));
        assert!(render_duplicates(&[]).contains("No identical"));
        assert!(render_cleanup(&[]).contains("Nothing"));
        assert!(render_growth(None).contains("Two scans"));
        assert!(render_activity(&[]).contains("None of your"));
    }

    #[test]
    fn growth_shows_the_sign() {
        let growth = Growth {
            since_ms: 0,
            total_change: -1_500_000_000,
            folders: vec![macmetry_disk::GrownFolder { path: "/a".into(), change: 2_000_000, size: 3 }],
        };
        let text = render_growth(Some(&growth));
        assert!(text.starts_with("-1.5 GB") && text.contains("+2.0 MB  /a"), "{text}");
    }
}
