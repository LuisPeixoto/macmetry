//! Removing what a person chose, and nothing else.
//!
//! Removal is in two steps. [`Remover::plan`] checks every path against the [`Rules`], measures it and returns a
//! single-use token. [`Remover::execute`] takes that token and removes exactly that list, after checking again that
//! each item is still the same file. Protected places are compared by identity (volume and file number), not by text,
//! so another spelling, a symbolic link or a firmlink does not get past them.

use crate::scan::{Progress, ScanOptions, scan};
use objc2_foundation::{NSFileManager, NSString, NSURL};
use serde::{Deserialize, Serialize};
use std::fs::Metadata;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// The most items in one plan.
const MAX_ITEMS: usize = 1000;
/// How long a confirmation stays valid.
const TOKEN_LIFE: Duration = Duration::from_secs(300);

/// Why a path cannot be removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    #[error("It no longer exists.")]
    Missing,
    #[error("It is not a full path.")]
    Invalid,
    #[error("It belongs to macOS or to an important folder, which macmetry does not remove.")]
    Protected,
    #[error("It holds a folder that macmetry does not remove.")]
    HoldsProtected,
    #[error("It is a volume, or holds another volume.")]
    Volume,
    #[error("It changed after you confirmed. Scan again before removing it.")]
    Changed,
}

/// The places that are never removed. Built for this Mac by [`Rules::for_home`].
#[derive(Debug, Clone, Default)]
pub struct Rules {
    /// These may not be removed, and neither may anything that holds them. What is inside may.
    pub exact: Vec<PathBuf>,
    /// Nothing inside these may be removed either.
    pub sealed: Vec<PathBuf>,
    /// Exceptions inside sealed places: caches and logs, which are made again.
    pub allowed: Vec<PathBuf>,
    /// Single items, not what surrounds them, that one plan may take out of a sealed place: what a chosen app left
    /// behind. Only the list given to [`Remover::plan_trash`] is ever here.
    granted: Vec<PathBuf>,
}

impl Rules {
    pub fn for_home(home: &Path, data_dir: &Path) -> Self {
        let h = |p: &str| home.join(p);
        let mut exact: Vec<PathBuf> =
            ["/", "/Applications", "/Users", "/Users/Shared", "/Volumes", "/opt"].iter().map(PathBuf::from).collect();
        exact.push(home.to_path_buf());
        // Other people's home folders.
        if let Ok(homes) = std::fs::read_dir("/Users") {
            exact.extend(homes.flatten().map(|e| e.path()));
        }
        for folder in
            ["Applications", "Desktop", "Documents", "Downloads", "Movies", "Music", "Pictures", "Public", ".Trash"]
        {
            exact.push(h(folder));
        }
        let mut sealed: Vec<PathBuf> = ["/System", "/Library", "/usr", "/bin", "/sbin", "/private", "/cores", "/dev"]
            .iter()
            .map(PathBuf::from)
            .collect();
        sealed.extend([h("Library"), h(".ssh"), h(".gnupg"), data_dir.to_path_buf()]);
        let allowed = vec![
            h("Library/Caches"),
            h("Library/Logs"),
            h("Library/Developer/Xcode/DerivedData"),
            h("Library/Developer/CoreSimulator/Devices"),
        ];
        Self { exact, sealed, allowed, granted: Vec::new() }
    }

    /// Checks one path. It must be absolute, without `..`, and exist.
    pub fn check(&self, path: &Path) -> Result<Metadata, Refusal> {
        if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err(Refusal::Invalid);
        }
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return Err(Refusal::Protected) };
        // Links in the folders above are resolved; a link as the item itself is removed, not followed.
        let parent = parent.canonicalize().map_err(|_| Refusal::Missing)?;
        let real = parent.join(name);
        let meta = real.symlink_metadata().map_err(|_| Refusal::Missing)?;
        let id = |m: &Metadata| (m.dev(), m.ino());
        let ids = |list: &[PathBuf]| -> Vec<(u64, u64)> {
            list.iter().filter_map(|p| p.metadata().ok()).map(|m| id(&m)).collect()
        };
        let (exact, sealed, allowed) = (ids(&self.exact), ids(&self.sealed), ids(&self.allowed));
        let me = id(&meta);

        if parent.metadata().map_err(|_| Refusal::Missing)?.dev() != meta.dev() {
            return Err(Refusal::Volume);
        }
        if exact.contains(&me) || sealed.contains(&me) {
            return Err(Refusal::Protected);
        }
        // Is a protected place inside this one? Walk up from each protected place looking for the item.
        for place in self.exact.iter().chain(&self.sealed) {
            let holds = place.ancestors().skip(1).any(|a| a.metadata().is_ok_and(|m| id(&m) == me));
            if holds && place.exists() {
                return Err(Refusal::HoldsProtected);
            }
        }
        // By identity, and without following a link: the grant is for that very item.
        if self.granted.iter().filter_map(|p| p.symlink_metadata().ok()).any(|m| id(&m) == me) {
            return Ok(meta);
        }
        // Is the item inside a sealed place? The nearest rule above it decides.
        for above in parent.ancestors() {
            let Ok(m) = above.metadata() else { continue };
            if allowed.contains(&id(&m)) {
                return Ok(meta);
            }
            if sealed.contains(&id(&m)) {
                return Err(Refusal::Protected);
            }
        }
        Ok(meta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Trash,
    Permanent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanItem {
    pub path: String,
    pub folder: bool,
    pub size: u64,
    /// Files and folders inside, 1 for a file.
    pub items: u64,
    #[serde(skip)]
    identity: (u64, u64),
    #[serde(skip)]
    modified: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub token: String,
    pub items: Vec<PlanItem>,
    pub size: u64,
    pub count: u64,
    /// The paths that will not be removed, and why.
    pub refused: Vec<(String, Refusal)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub path: String,
    /// `None` when it was removed.
    pub error: Option<String>,
    /// Set when macmetry itself refused, so the interface can say why in its own language.
    pub refusal: Option<Refusal>,
    pub size: u64,
}

enum Failure {
    Refused(Refusal),
    System(String),
}

pub struct Remover {
    rules: Rules,
    pending: Option<Pending>,
}

struct Pending {
    plan: Plan,
    made: Instant,
    /// The rules the plan was checked with, to check it again by the same ones.
    rules: Rules,
    /// Set for a plan that may only go to the Trash.
    trash_only: bool,
}

fn token() -> std::io::Result<String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Whether another file system is mounted somewhere inside `path`.
fn holds_mount(path: &Path, dev: u64) -> bool {
    let Ok(entries) = crate::bulk::read_folder(path) else { return false };
    entries.iter().any(|m| {
        m.kind == crate::bulk::Kind::Folder
            && (m.mount_point || u64::from(m.dev) != dev || holds_mount(&path.join(&m.name), dev))
    })
}

fn trash(path: &Path) -> Result<(), String> {
    let text = path.to_str().ok_or("Its name cannot be read.")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| e.localizedDescription().to_string())
}

impl Remover {
    pub fn new(rules: Rules) -> Self {
        Self { rules, pending: None }
    }

    /// Checks and measures `paths`. Replaces any earlier plan. A path inside another listed folder is dropped.
    /// Why this path would not be removed, so the interface can show it before anything is chosen.
    pub fn refusal(&self, path: &str) -> Option<Refusal> {
        self.rules.check(Path::new(path)).err()
    }

    pub fn plan(&mut self, paths: &[String]) -> Result<Plan, String> {
        self.plan_with(paths, self.rules.clone(), false)
    }

    /// A plan that may also take `granted`, exact items the rules would keep, and that can only move them to the
    /// Trash, from where they can be put back.
    pub fn plan_trash(&mut self, paths: &[String], granted: Vec<PathBuf>) -> Result<Plan, String> {
        let rules = Rules { granted, ..self.rules.clone() };
        self.plan_with(paths, rules, true)
    }

    fn plan_with(&mut self, paths: &[String], rules: Rules, trash_only: bool) -> Result<Plan, String> {
        self.pending = None;
        if paths.is_empty() || paths.len() > MAX_ITEMS {
            return Err(format!("Choose between 1 and {MAX_ITEMS} items."));
        }
        let mut sorted: Vec<&String> = paths.iter().collect();
        sorted.sort();
        sorted.dedup();
        let (mut items, mut refused): (Vec<PlanItem>, Vec<(String, Refusal)>) = (Vec::new(), Vec::new());
        for path in sorted {
            let p = Path::new(path);
            if items.iter().any(|i| i.folder && p.starts_with(&i.path)) {
                continue;
            }
            let meta = match rules.check(p) {
                Ok(meta) => meta,
                Err(why) => {
                    refused.push((path.clone(), why));
                    continue;
                }
            };
            if meta.is_dir() && holds_mount(p, meta.dev()) {
                refused.push((path.clone(), Refusal::Volume));
                continue;
            }
            let (size, count) = if meta.is_dir() {
                let cancel = AtomicBool::new(false);
                scan(p, ScanOptions::default(), &Progress::default(), &cancel)
                    .map(|t| (t.total(), t.items))
                    .map_err(|e| e.to_string())?
            } else {
                (meta.blocks() * 512, 1)
            };
            items.push(PlanItem {
                path: path.clone(),
                folder: meta.is_dir(),
                size,
                items: count,
                identity: (meta.dev(), meta.ino()),
                modified: meta.mtime(),
            });
        }
        let plan = Plan {
            token: token().map_err(|e| e.to_string())?,
            size: items.iter().map(|i| i.size).sum(),
            count: items.iter().map(|i| i.items).sum(),
            items,
            refused,
        };
        self.pending = Some(Pending { plan: plan.clone(), made: Instant::now(), rules, trash_only });
        Ok(plan)
    }

    /// Removes what the plan with this token lists. The token works once.
    pub fn execute(&mut self, token: &str, mode: Mode) -> Result<Vec<Outcome>, String> {
        let Some(Pending { plan, made, rules, trash_only }) = self.pending.take() else {
            return Err("Confirm the list again.".into());
        };
        if plan.token != token || made.elapsed() > TOKEN_LIFE {
            return Err("Confirm the list again.".into());
        }
        if trash_only && mode != Mode::Trash {
            return Err("These can only be moved to the Trash.".into());
        }
        Ok(plan
            .items
            .iter()
            .map(|item| {
                let failed = remove(&rules, item, mode).err();
                let refusal = match &failed {
                    Some(Failure::Refused(why)) => Some(*why),
                    _ => None,
                };
                let error = failed.map(|f| match f {
                    Failure::Refused(why) => why.to_string(),
                    Failure::System(text) => text,
                });
                Outcome { path: item.path.clone(), size: item.size, error, refusal }
            })
            .collect())
    }
}

fn remove(rules: &Rules, item: &PlanItem, mode: Mode) -> Result<(), Failure> {
    let path = Path::new(&item.path);
    let meta = rules.check(path).map_err(Failure::Refused)?;
    let changed = (meta.dev(), meta.ino()) != item.identity
        || meta.is_dir() != item.folder
        || (!item.folder && meta.mtime() != item.modified);
    if changed {
        return Err(Failure::Refused(Refusal::Changed));
    }
    if item.folder && holds_mount(path, meta.dev()) {
        return Err(Failure::Refused(Refusal::Volume));
    }
    let done = match mode {
        Mode::Trash => trash(path),
        // Neither call follows a symbolic link.
        Mode::Permanent if item.folder => std::fs::remove_dir_all(path).map_err(|e| e.to_string()),
        Mode::Permanent => std::fs::remove_file(path).map_err(|e| e.to_string()),
    };
    done.map_err(Failure::System)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    /// A pretend home inside a temporary folder. The real system rules do not apply, so nothing real is at risk.
    fn home() -> (tempfile::TempDir, PathBuf, Rules) {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap().join("home");
        for f in
            ["Documents/work", "Downloads", "Library/Preferences", "Library/Caches/app", "Projects/old/target", ".data"]
        {
            fs::create_dir_all(home.join(f)).unwrap();
        }
        fs::write(home.join("Projects/old/target/big.bin"), vec![1u8; 50_000]).unwrap();
        let mut rules = Rules::for_home(&home, &home.join(".data"));
        // The temporary folder is under /private, which is sealed on a real Mac.
        rules.sealed.retain(|p| p.starts_with(&home));
        rules.exact.retain(|p| p.starts_with(&home));
        (dir, home, rules)
    }

    fn refusal(rules: &Rules, path: &Path) -> Option<Refusal> {
        rules.check(path).err()
    }

    #[test]
    fn protected_places_are_refused_however_they_are_written() {
        let (_dir, home, rules) = home();
        for p in ["", "Documents", "Library", "Library/Preferences", ".data", "Library/Caches"] {
            let r = refusal(&rules, &home.join(p));
            assert!(matches!(r, Some(Refusal::Protected | Refusal::HoldsProtected)), "{p}: {r:?}");
        }
        assert_eq!(refusal(&rules, home.parent().unwrap()), Some(Refusal::HoldsProtected));
        assert_eq!(refusal(&rules, &home.join("documents")), Some(Refusal::Protected), "the volume ignores case");
        symlink(home.join("Library"), home.join("Projects/shortcut")).unwrap();
        assert_eq!(refusal(&rules, &home.join("Projects/shortcut/Preferences")), Some(Refusal::Protected));
        assert_eq!(refusal(&rules, &home.join("Projects/../Documents")), Some(Refusal::Invalid));
        assert_eq!(refusal(&rules, Path::new("Documents")), Some(Refusal::Invalid));
        assert_eq!(refusal(&rules, &home.join("nope")), Some(Refusal::Missing));
    }

    #[test]
    fn what_a_person_made_and_caches_can_go() {
        let (_dir, home, rules) = home();
        for p in ["Documents/work", "Library/Caches/app", "Projects/old/target", "Projects"] {
            assert_eq!(refusal(&rules, &home.join(p)), None, "{p}");
        }
    }

    #[test]
    fn the_real_rules_refuse_the_system() {
        let real = Rules::for_home(Path::new("/Users/nobody"), Path::new("/Users/nobody/x"));
        for p in ["/System", "/usr/bin", "/private/var", "/Library", "/Applications", "/Users", "/Volumes"] {
            assert!(real.check(Path::new(p)).is_err(), "{p}");
        }
    }

    #[test]
    fn a_plan_measures_removes_and_its_token_works_once() {
        let (_dir, home, rules) = home();
        let target = home.join("Projects/old/target").display().to_string();
        let inside = home.join("Projects/old/target/big.bin").display().to_string();
        let mut remover = Remover::new(rules);
        let plan = remover.plan(&[target.clone(), inside, home.join("Documents").display().to_string()]).unwrap();
        assert_eq!((plan.items.len(), plan.refused.len()), (1, 1));
        assert!(plan.size >= 50_000);
        assert!(remover.execute("wrong", Mode::Permanent).is_err());
        assert!(remover.execute(&plan.token, Mode::Permanent).is_err(), "a wrong guess used up the plan");
        let plan = remover.plan(std::slice::from_ref(&target)).unwrap();
        let done = remover.execute(&plan.token, Mode::Permanent).unwrap();
        assert_eq!(done[0].error, None);
        assert!(!Path::new(&target).exists() && home.join("Projects/old").exists());
        assert!(remover.execute(&plan.token, Mode::Permanent).is_err());
    }

    #[test]
    fn an_item_that_changed_after_the_confirmation_is_left_alone() {
        let (_dir, home, rules) = home();
        let file = home.join("Downloads/a.txt");
        fs::write(&file, "one").unwrap();
        let mut remover = Remover::new(rules);
        let plan = remover.plan(&[file.display().to_string()]).unwrap();
        fs::rename(&file, home.join("Downloads/moved")).unwrap();
        fs::write(&file, "another file with the same name").unwrap();
        let done = remover.execute(&plan.token, Mode::Permanent).unwrap();
        assert_eq!(done[0].error.as_deref(), Some(Refusal::Changed.to_string().as_str()));
        assert!(file.exists());
    }

    #[test]
    fn a_failure_is_reported_and_the_others_still_go() {
        let (_dir, home, rules) = home();
        let locked = home.join("Projects/locked");
        fs::create_dir_all(locked.join("sub")).unwrap();
        fs::write(locked.join("sub/f"), "x").unwrap();
        let free = home.join("Projects/free");
        fs::write(&free, "x").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
        let mut remover = Remover::new(rules);
        let plan = remover.plan(&[free.display().to_string(), locked.join("sub").display().to_string()]).unwrap();
        let done = remover.execute(&plan.token, Mode::Permanent).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(done.iter().filter(|o| o.error.is_none()).count(), 1);
        assert!(!free.exists() && locked.join("sub").exists());
    }

    /// Puts one file made by the test into the real Trash and removes it from there.
    #[test]
    #[ignore]
    fn moves_to_the_real_trash() {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let name = format!("macmetry-trash-test-{}", std::process::id());
        let file = home.join(&name);
        fs::write(&file, "test").unwrap();
        trash(&file).unwrap();
        assert!(!file.exists());
        let _ = fs::remove_file(home.join(".Trash").join(&name));
    }
}
