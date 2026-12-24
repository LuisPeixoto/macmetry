//! Crashes and kernel panics, from the reports macOS writes in `DiagnosticReports`. Only a report's name, date and
//! first line are read: that line says what kind it is and which program it is about. What the report holds (stacks,
//! paths, what was in memory) is never read.

use macmetry_core::timeline::{Happening, HappeningKind};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// A first line is a short line of JSON; this is far more than one needs.
const HEADER_BYTES: u64 = 4096;
/// The most files looked at in one folder, so a folder stuffed with them cannot stall a reading.
const MAX_FILES: usize = 2_000;
const MAX_NAME: usize = 80;

/// The folders macOS writes reports to, with the ones it has put aside. The system's need an administrator's account.
fn folders() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/Library/Logs/DiagnosticReports")];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join("Library/Logs/DiagnosticReports"));
    }
    roots.iter().flat_map(|r| [r.clone(), r.join("Retired")]).collect()
}

/// What a report is, from its file name and first line. `None` for the kinds that are not a crash or a panic, such as
/// a program using much CPU or memory running out.
fn classify(file_name: &str, header: &str) -> Option<(HappeningKind, Option<String>)> {
    if file_name.ends_with(".panic") {
        return Some((HappeningKind::Panic, None));
    }
    if !file_name.ends_with(".ips") {
        return None;
    }
    let header: serde_json::Value = serde_json::from_str(header).ok()?;
    match header.get("bug_type")?.as_str()? {
        "210" => Some((HappeningKind::Panic, None)),
        "109" | "309" => {
            let name = header.get("app_name").or_else(|| header.get("name"))?.as_str()?;
            let name: String = name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
            Some((HappeningKind::Crash, Some(name).filter(|n| !n.is_empty())))
        }
        _ => None,
    }
}

fn first_line(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(HEADER_BYTES).read_to_end(&mut bytes).ok()?;
    let line = bytes.split(|&b| b == b'\n').next()?;
    Some(String::from_utf8_lossy(line).into_owned())
}

/// The crashes and panics in `folder` written from `from_ms` on. A folder that cannot be read has none.
fn read_folder(folder: &Path, from_ms: u64) -> Vec<Happening> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    entries
        .take(MAX_FILES)
        .filter_map(|entry| {
            let entry = entry.ok()?;
            // Not following links: only real files macOS wrote here.
            let meta = entry.path().symlink_metadata().ok()?;
            let written = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
            if !meta.is_file() || written < from_ms {
                return None;
            }
            let name = entry.file_name().into_string().ok()?;
            if !(name.ends_with(".ips") || name.ends_with(".panic")) {
                return None;
            }
            let (kind, app) = classify(&name, &first_line(&entry.path())?)?;
            Some(Happening { app, ..Happening::new(written, kind) })
        })
        .collect()
}

/// The crashes and kernel panics since `from_ms`, oldest first.
pub fn since(from_ms: u64) -> Vec<Happening> {
    let mut found: Vec<Happening> = folders().iter().flat_map(|f| read_folder(f, from_ms)).collect();
    found.sort_by_key(|h| h.ts_ms);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRASH: &str = r#"{"app_name":"Figma","bug_type":"309","name":"Figma"}"#;

    #[test]
    fn only_crashes_and_panics_count() {
        let figma = Some((HappeningKind::Crash, Some("Figma".to_string())));
        assert_eq!(classify("Figma-2026.ips", CRASH), figma);
        assert_eq!(classify("panic-full-2026.panic", "anything"), Some((HappeningKind::Panic, None)));
        assert_eq!(classify("x.ips", r#"{"bug_type":"210"}"#), Some((HappeningKind::Panic, None)));
        for (name, header) in [
            ("JetsamEvent.ips", r#"{"bug_type":"298"}"#),
            ("cpu.diag", CRASH),
            ("bad.ips", "not json"),
            ("none.ips", "{}"),
        ] {
            assert_eq!(classify(name, header), None, "{name}");
        }
    }

    #[test]
    fn reads_the_first_line_of_real_files_and_no_links() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Figma.ips"), format!("{CRASH}\n{{\"secret\":1}}\n")).unwrap();
        std::fs::write(dir.path().join("notes.txt"), CRASH).unwrap();
        std::os::unix::fs::symlink(dir.path().join("Figma.ips"), dir.path().join("link.ips")).unwrap();
        let found = read_folder(dir.path(), 0);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].kind, found[0].app.as_deref()), (HappeningKind::Crash, Some("Figma")));
        assert!(read_folder(dir.path(), u64::MAX).is_empty());
        assert!(read_folder(&dir.path().join("missing"), 0).is_empty());
    }
}
