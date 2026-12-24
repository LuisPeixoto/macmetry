//! The installed apps, and what each one left in the Library. Everything here only reads.
//!
//! A leftover is matched by the app's exact bundle identifier, or by its exact name, never by one that looks like it.
//! What another installed app may also be using is marked as shared, and is not suggested.

use crate::scan::{Progress, ScanOptions, scan};
use serde::Serialize;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

/// The most apps listed, and the most read from a `Info.plist`.
const MAX_APPS: usize = 2000;
const MAX_PLIST: u64 = 4 * 1024 * 1024;
/// macmetry's own identifier: it does not offer to remove itself.
pub const OWN_ID: &str = "dev.macmetry.app";

/// The processors an app has code for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Arch {
    Universal,
    AppleSilicon,
    Intel,
}

/// Why an app is not offered for removal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// Made by Apple.
    Apple,
    /// This app.
    Itself,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InstalledApp {
    pub name: String,
    pub path: String,
    pub bundle_id: Option<String>,
    pub version: Option<String>,
    pub arch: Option<Arch>,
    /// When it was last opened, where Spotlight knows.
    pub last_used_ms: Option<u64>,
    pub keep: Option<Keep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftoverKind {
    Caches,
    Preferences,
    Support,
    Container,
    GroupContainer,
    Logs,
    SavedState,
    WebData,
    LaunchAgent,
    LaunchDaemon,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Leftover {
    pub path: String,
    pub kind: LeftoverKind,
    /// `None` when macOS does not let it be measured.
    pub size: Option<u64>,
    /// In the person's own Library; the system's needs an administrator and is only listed.
    pub removable: bool,
    /// Found by the app's name or shared by design, so it may hold another app's data.
    pub shared: bool,
}

impl Leftover {
    /// Whether it is chosen before the person says anything.
    pub fn suggested(&self) -> bool {
        self.removable && !self.shared
    }
}

/// An identifier safe to build a path from.
fn valid_id(id: &str) -> bool {
    id.len() <= 200
        && id.contains('.')
        && !id.contains("..")
        && !id.starts_with('.')
        && !id.ends_with('.')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn valid_name(name: &str) -> bool {
    name.len() >= 2 && !name.starts_with('.') && !name.contains('/')
}

/// The processors in a Mach-O file, from its first bytes.
pub fn arch_of(header: &[u8]) -> Option<Arch> {
    const X86_64: u32 = 0x0100_0007;
    const ARM64: u32 = 0x0100_000c;
    let big = |at: usize| Some(u32::from_be_bytes(header.get(at..at + 4)?.try_into().ok()?));
    let little = |at: usize| Some(u32::from_le_bytes(header.get(at..at + 4)?.try_into().ok()?));
    let found = |types: &[u32]| match (types.contains(&ARM64), types.contains(&X86_64)) {
        (true, true) => Some(Arch::Universal),
        (true, false) => Some(Arch::AppleSilicon),
        (false, true) => Some(Arch::Intel),
        (false, false) => None,
    };
    match big(0)? {
        magic @ (0xcafe_babe | 0xcafe_babf) => {
            let (count, step) = (big(4)? as usize, if magic == 0xcafe_babf { 32 } else { 20 });
            // A Java class file starts the same way, with a much larger number here.
            if count > 20 {
                return None;
            }
            found(&(0..count).filter_map(|i| big(8 + i * step)).collect::<Vec<_>>())
        }
        0xcffa_edfe => found(&[little(4)?]),
        _ => None,
    }
}

fn read_start(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// One app from its bundle.
pub fn read_app(bundle: &Path) -> Option<InstalledApp> {
    let name = bundle.file_name()?.to_str()?.strip_suffix(".app")?.to_string();
    let info = read_start(&bundle.join("Contents/Info.plist"), MAX_PLIST)
        .and_then(|bytes| plist::Value::from_reader(std::io::Cursor::new(bytes)).ok())
        .and_then(plist::Value::into_dictionary);
    let text = |key: &str| info.as_ref()?.get(key)?.as_string().map(str::to_string);
    let bundle_id = text("CFBundleIdentifier").filter(|id| valid_id(id));
    let arch = text("CFBundleExecutable")
        .filter(|e| !e.contains('/'))
        .and_then(|e| read_start(&bundle.join("Contents/MacOS").join(e), 4096))
        .and_then(|bytes| arch_of(&bytes));
    let keep = match bundle_id.as_deref() {
        Some(id) if id.to_ascii_lowercase().starts_with("com.apple.") => Some(Keep::Apple),
        Some(OWN_ID) => Some(Keep::Itself),
        _ => None,
    };
    Some(InstalledApp {
        name,
        path: bundle.to_str()?.to_string(),
        bundle_id,
        version: text("CFBundleShortVersionString"),
        arch,
        last_used_ms: None,
        keep,
    })
}

/// The apps in these folders and in the folders just inside them, by name.
pub fn list_apps(folders: &[PathBuf]) -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    let mut look = |folder: &Path, deeper: &mut Vec<PathBuf>| {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for entry in entries.flatten() {
            // A link to an app is not an installed app: removing it would leave the app.
            if !entry.file_type().is_ok_and(|t| t.is_dir()) || apps.len() >= MAX_APPS {
                continue;
            }
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "app") {
                apps.extend(read_app(&path));
            } else {
                deeper.push(path);
            }
        }
    };
    let mut inside = Vec::new();
    for folder in folders {
        look(folder, &mut inside);
    }
    for folder in inside {
        look(&folder, &mut Vec::new());
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.path.cmp(&b.path)));
    apps
}

/// `YYYY-MM-DD HH:MM:SS +0000` as milliseconds since 1970.
fn parse_date(text: &str) -> Option<u64> {
    let (date, rest) = text.trim().split_once(' ')?;
    let time = rest.strip_suffix(" +0000")?;
    let number = |s: Option<&str>| s?.parse::<i64>().ok();
    let mut d = date.split('-');
    let (year, month, day) = (number(d.next())?, number(d.next())?, number(d.next())?);
    let mut t = time.split(':');
    let (hour, minute, second) = (number(t.next())?, number(t.next())?, number(t.next())?);
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days since 1970 in the proleptic Gregorian calendar, counting years from March.
    let y = if month <= 2 { year - 1 } else { year };
    let (era, of_era) = (y.div_euclid(400), y.rem_euclid(400));
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    u64::try_from((days * 86_400 + hour * 3600 + minute * 60 + second) * 1000).ok()
}

/// Asks Spotlight when each app was last opened. An app it knows nothing about stays without a date.
pub fn add_last_used(apps: &mut [InstalledApp]) {
    if apps.is_empty() {
        return;
    }
    let out = Command::new("/usr/bin/mdls")
        .args(["-raw", "-name", "kMDItemLastUsedDate"])
        .args(apps.iter().map(|a| &a.path))
        .output();
    let Ok(out) = out else { return };
    let text = String::from_utf8_lossy(&out.stdout);
    let values: Vec<&str> = text.split('\0').collect();
    // One value for each path, or the answers cannot be matched to them.
    if values.len() == apps.len() {
        for (app, value) in apps.iter_mut().zip(values) {
            app.last_used_ms = parse_date(value);
        }
    }
}

/// Bytes on disk of a file or a folder; `None` when it cannot be read.
pub fn size_of(path: &Path) -> Option<u64> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_dir() {
        return Some(meta.blocks() * 512);
    }
    std::fs::read_dir(path).ok()?;
    let cancel = AtomicBool::new(false);
    scan(path, ScanOptions::default(), &Progress::default(), &cancel).ok().map(|t| t.total())
}

/// Whether `name` is `<id>.<host>.plist`, the preferences of one Mac.
fn by_host(name: &str, id: &str) -> bool {
    let host = name.strip_prefix(id).and_then(|r| r.strip_prefix('.')).and_then(|r| r.strip_suffix(".plist"));
    host.is_some_and(|h| matches!(h.len(), 12 | 36) && h.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
}

/// What `app` left in `home`'s Library and in the system's. `installed` is every app, to see what two of them share.
pub fn leftovers(app: &InstalledApp, installed: &[InstalledApp], home: &Path, system: &Path) -> Vec<Leftover> {
    use LeftoverKind as K;
    let library = home.join("Library");
    let others: Vec<&InstalledApp> = installed.iter().filter(|a| a.path != app.path).collect();
    let mut found: Vec<Leftover> = Vec::new();
    let mut add = |path: PathBuf, kind: K, removable: bool, shared: bool| {
        // A link counts as itself; what it points at is never measured or removed.
        let Some(text) = path.to_str() else { return };
        if path.symlink_metadata().is_ok() && !found.iter().any(|f| f.path == text) {
            found.push(Leftover { path: text.to_string(), kind, size: size_of(&path), removable, shared });
        }
    };

    if let Some(id) = app.bundle_id.as_deref().filter(|id| valid_id(id)) {
        // A second copy of the app uses the same folders.
        let twice = others.iter().any(|a| a.bundle_id.as_deref() == Some(id));
        for (folder, file, kind) in [
            ("Caches", id.to_string(), K::Caches),
            ("Preferences", format!("{id}.plist"), K::Preferences),
            ("Application Support", id.to_string(), K::Support),
            ("Containers", id.to_string(), K::Container),
            ("Logs", id.to_string(), K::Logs),
            ("Saved Application State", format!("{id}.savedState"), K::SavedState),
            ("HTTPStorages", id.to_string(), K::WebData),
            ("HTTPStorages", format!("{id}.binarycookies"), K::WebData),
            ("WebKit", id.to_string(), K::WebData),
            ("LaunchAgents", format!("{id}.plist"), K::LaunchAgent),
        ] {
            add(library.join(folder).join(file), kind, true, twice);
        }
        if let Ok(entries) = std::fs::read_dir(library.join("Preferences/ByHost")) {
            for entry in entries.flatten() {
                if entry.file_name().to_str().is_some_and(|n| by_host(n, id)) {
                    add(entry.path(), K::Preferences, true, twice);
                }
            }
        }
        // Group containers are made to be shared, so none is suggested.
        if let Ok(entries) = std::fs::read_dir(library.join("Group Containers")) {
            let suffix = format!(".{id}");
            for entry in entries.flatten() {
                if entry.file_name().to_str().is_some_and(|n| n.ends_with(&suffix)) {
                    add(entry.path(), K::GroupContainer, true, true);
                }
            }
        }
        for (folder, file, kind) in [
            ("Application Support", id.to_string(), K::Support),
            ("Preferences", format!("{id}.plist"), K::Preferences),
            ("LaunchAgents", format!("{id}.plist"), K::LaunchAgent),
            ("LaunchDaemons", format!("{id}.plist"), K::LaunchDaemon),
        ] {
            add(system.join(folder).join(file), kind, false, twice);
        }
    }

    // A folder named like the app may be a company's, holding several of its apps: it is never suggested.
    if valid_name(&app.name) {
        for (folder, kind) in [("Application Support", K::Support), ("Caches", K::Caches), ("Logs", K::Logs)] {
            add(library.join(folder).join(&app.name), kind, true, true);
        }
    }
    found
}

/// The paths to hand to a removal plan for this app: the bundle and the chosen leftovers, and which of them the
/// rules must be told to allow. Refuses an app that is kept, and any path that is not one of its removable leftovers.
pub fn removal(app: &InstalledApp, found: &[Leftover], chosen: &[String]) -> Result<(Vec<String>, Vec<PathBuf>), Keep> {
    if let Some(keep) = app.keep {
        return Err(keep);
    }
    let granted: Vec<&Leftover> = found.iter().filter(|l| l.removable && chosen.contains(&l.path)).collect();
    let mut paths = vec![app.path.clone()];
    paths.extend(granted.iter().map(|l| l.path.clone()));
    Ok((paths, granted.iter().map(|l| PathBuf::from(&l.path)).collect()))
}

/// Where apps are installed for one person.
pub fn app_folders(home: &Path) -> Vec<PathBuf> {
    vec![PathBuf::from("/Applications"), home.join("Applications")]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    fn bundle(folder: &Path, name: &str, id: &str) -> PathBuf {
        let path = folder.join(format!("{name}.app"));
        fs::create_dir_all(path.join("Contents/MacOS")).unwrap();
        fs::write(
            path.join("Contents/Info.plist"),
            format!(
                "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string>\
                 <key>CFBundleExecutable</key><string>run</string>\
                 <key>CFBundleShortVersionString</key><string>2.1</string></dict></plist>"
            ),
        )
        .unwrap();
        // A thin x86_64 header.
        fs::write(path.join("Contents/MacOS/run"), [0xcf, 0xfa, 0xed, 0xfe, 7, 0, 0, 1]).unwrap();
        path
    }

    fn touch(path: PathBuf) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }

    #[test]
    fn lists_apps_with_what_their_bundles_say() {
        let dir = tempfile::tempdir().unwrap();
        bundle(dir.path(), "Player", "com.example.player");
        bundle(&dir.path().join("Utilities"), "Tool", "com.apple.tool");
        symlink(dir.path().join("Player.app"), dir.path().join("Link.app")).unwrap();
        fs::create_dir_all(dir.path().join("Broken.app")).unwrap();
        let apps = list_apps(&[dir.path().to_path_buf()]);
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Broken", "Player", "Tool"], "a link to an app is not listed");
        assert_eq!(apps[1].bundle_id.as_deref(), Some("com.example.player"));
        assert_eq!((apps[1].version.as_deref(), apps[1].arch), (Some("2.1"), Some(Arch::Intel)));
        assert_eq!((apps[0].bundle_id.as_deref(), apps[0].arch), (None, None));
        assert_eq!((apps[1].keep, apps[2].keep), (None, Some(Keep::Apple)));
    }

    #[test]
    fn reads_the_processors_from_the_header() {
        let fat = |types: &[u32]| {
            let mut bytes = 0xcafe_babe_u32.to_be_bytes().to_vec();
            bytes.extend((types.len() as u32).to_be_bytes());
            for t in types {
                bytes.extend(t.to_be_bytes());
                bytes.extend([0; 16]);
            }
            bytes
        };
        assert_eq!(arch_of(&fat(&[0x0100_0007, 0x0100_000c])), Some(Arch::Universal));
        assert_eq!(arch_of(&fat(&[0x0100_000c])), Some(Arch::AppleSilicon));
        let mut class_file = 0xcafe_babe_u32.to_be_bytes().to_vec();
        class_file.extend(61u32.to_be_bytes());
        assert_eq!(arch_of(&class_file), None);
        assert_eq!(arch_of(b"#!/bin/sh"), None);
        assert_eq!(arch_of(&[0xca]), None);
    }

    #[test]
    fn a_leftover_needs_the_exact_identifier() {
        let dir = tempfile::tempdir().unwrap();
        let (apps, home, system) = (dir.path().join("apps"), dir.path().join("home"), dir.path().join("system"));
        bundle(&apps, "Player", "com.example.player");
        let l = home.join("Library");
        touch(l.join("Caches/com.example.player/a"));
        touch(l.join("Preferences/com.example.player.plist"));
        touch(l.join("Preferences/ByHost/com.example.player.0A1B2C3D4E5F.plist"));
        touch(l.join("Application Support/Player/save"));
        touch(l.join("Group Containers/TEAM.com.example.player/x"));
        touch(system.join("LaunchDaemons/com.example.player.plist"));
        // Look alike, and must not be found.
        touch(l.join("Caches/com.example.player2/a"));
        touch(l.join("Caches/com.example/a"));
        touch(l.join("Preferences/com.example.player.helper.plist"));
        touch(l.join("Preferences/ByHost/com.example.player.extra.plist"));
        let installed = list_apps(std::slice::from_ref(&apps));
        let found = leftovers(&installed[0], &installed, &home, &system);
        let paths: Vec<String> = found.iter().map(|f| f.path.replace(&dir.path().display().to_string(), "")).collect();
        assert_eq!(found.len(), 6, "{paths:?}");
        assert!(!paths.iter().any(|p| p.contains("player2") || p.ends_with("helper.plist")), "{paths:?}");
        let by = |end: &str| found.iter().find(|f| f.path.ends_with(end)).unwrap();
        assert!(by("Caches/com.example.player").suggested());
        assert!(!by("Application Support/Player").suggested(), "found by name");
        assert!(!by("TEAM.com.example.player").suggested(), "made to be shared");
        assert!(!by("LaunchDaemons/com.example.player.plist").removable);
    }

    #[test]
    fn a_plan_takes_the_chosen_leftovers_and_nothing_else_from_the_library() {
        use crate::remove::{Mode, Refusal, Remover, Rules};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (apps, home) = (root.join("apps"), root.join("home"));
        bundle(&apps, "Player", "com.example.player");
        let l = home.join("Library");
        touch(l.join("Preferences/com.example.player.plist"));
        touch(l.join("Preferences/com.example.other.plist"));
        touch(l.join("Application Support/Player/save"));
        let installed = list_apps(std::slice::from_ref(&apps));
        let found = leftovers(&installed[0], &installed, &home, &root.join("system"));
        let mine = l.join("Preferences/com.example.player.plist").display().to_string();
        let other = l.join("Preferences/com.example.other.plist").display().to_string();
        let (paths, granted) = removal(&installed[0], &found, &[mine.clone(), other.clone()]).unwrap();
        assert_eq!(paths, [installed[0].path.clone(), mine.clone()], "another app's file cannot be slipped in");

        let mut rules = Rules::for_home(&home, &home.join(".data"));
        // The temporary folder is under /private, which is sealed on a real Mac.
        rules.sealed.retain(|p| p.starts_with(&home));
        rules.exact.retain(|p| p.starts_with(&home));
        let mut remover = Remover::new(rules);
        assert_eq!(remover.plan(&paths).unwrap().refused, [(mine.clone(), Refusal::Protected)], "no grant, no removal");
        let plan = remover.plan_trash(&paths, granted.clone()).unwrap();
        assert!(plan.refused.is_empty() && plan.items.len() == 2, "{plan:?}");
        assert!(remover.execute(&plan.token, Mode::Permanent).is_err(), "only to the Trash");
        assert!(Path::new(&mine).exists() && Path::new(&installed[0].path).exists());
        // The grant is for one item: not the file beside it, nor the folder that holds it.
        let beside = remover.plan_trash(&[other], granted.clone()).unwrap();
        assert!(beside.items.is_empty(), "{beside:?}");
        let above = remover.plan_trash(&[l.join("Preferences").display().to_string()], granted).unwrap();
        assert!(above.items.is_empty(), "{above:?}");
    }

    #[test]
    fn apple_apps_and_macmetry_are_not_removed() {
        let dir = tempfile::tempdir().unwrap();
        bundle(dir.path(), "Notes", "com.apple.Notes");
        bundle(dir.path(), "macmetry", OWN_ID);
        for app in list_apps(&[dir.path().to_path_buf()]) {
            assert!(removal(&app, &[], &[]).is_err(), "{}", app.name);
        }
    }

    #[test]
    fn a_second_copy_shares_everything() {
        let dir = tempfile::tempdir().unwrap();
        let (apps, home) = (dir.path().join("apps"), dir.path().join("home"));
        bundle(&apps, "Player", "com.example.player");
        bundle(&apps, "Player copy", "com.example.player");
        touch(home.join("Library/Caches/com.example.player/a"));
        let installed = list_apps(std::slice::from_ref(&apps));
        let found = leftovers(&installed[0], &installed, &home, &dir.path().join("system"));
        assert!(found.iter().all(|f| !f.suggested()), "{found:?}");
    }

    #[test]
    fn an_identifier_cannot_leave_the_library() {
        for bad in ["../x.y", "a/b.c", "..", ".hidden", "nodots", "a..b"] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert!(valid_id("com.example.My-App_2"));
    }

    #[test]
    fn reads_the_dates_spotlight_prints() {
        assert_eq!(parse_date("1970-01-02 00:00:01 +0000"), Some(86_401_000));
        assert_eq!(parse_date("2026-12-24 12:00:00 +0000"), Some(1_798_113_600_000));
        assert_eq!(parse_date("2024-02-29 00:00:00 +0000"), Some(1_709_164_800_000));
        assert_eq!(parse_date("(null)"), None);
    }
}
