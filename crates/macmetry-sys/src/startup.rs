//! What opens with the Mac: login items, agents and daemons. They are read from the `launchd` property lists and from
//! the record macOS keeps of background items, and only the person's own agents can be turned off and on.
//!
//! The background record is not documented. When it does not read as expected, what it alone tells is left out.

use crate::process;
use crate::signature::{Signer, signer_of};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const LAUNCHCTL: &str = "/bin/launchctl";
const BACKGROUND: &str = "/private/var/db/com.apple.backgroundtaskmanagement";
const MAX_FILES: usize = 500;
const MAX_PLIST: u64 = 1024 * 1024;
const MAX_BACKGROUND: u64 = 16 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(5);

/// The bits of a background item's type.
const LOGIN_ITEM: i64 = 0x4;
const AGENT: i64 = 0x8;
const DAEMON: i64 = 0x10;
/// Set on those that come from a plist in a `Launch` folder, which are read from there.
const LEGACY: i64 = 0x10000;
/// The bits of its disposition: registered to open, and allowed by the person in System Settings.
const ENABLED: i64 = 0x1;
const ALLOWED: i64 = 0x2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupKind {
    LoginItem,
    Agent,
    Daemon,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StartupItem {
    pub label: String,
    pub name: String,
    pub kind: StartupKind,
    /// The property list it comes from, for those that have one.
    pub file: Option<String>,
    pub program: Option<String>,
    pub developer: Option<String>,
    pub enabled: bool,
    /// Turned off by the person in System Settings, which macmetry cannot undo.
    pub blocked: bool,
    /// One of the person's own agents, which can be turned off and on here.
    pub can_toggle: bool,
    /// What its process holds now; `None` when it is not running or cannot be told apart.
    pub memory_bytes: Option<u64>,
}

/// What a `launchd` property list says.
#[derive(Debug, PartialEq, Eq)]
struct Job {
    label: String,
    program: Option<String>,
    disabled: bool,
}

fn parse_job(bytes: &[u8]) -> Option<Job> {
    let dict = plist::Value::from_reader(std::io::Cursor::new(bytes)).ok()?.into_dictionary()?;
    let label = dict.get("Label")?.as_string()?.to_string();
    if !valid_label(&label) {
        return None;
    }
    let first_argument = || dict.get("ProgramArguments")?.as_array()?.first()?.as_string();
    let program = dict.get("Program").and_then(|p| p.as_string()).or_else(first_argument).map(str::to_string);
    let disabled = dict.get("Disabled").and_then(|d| d.as_boolean()).unwrap_or(false);
    Some(Job { label, program, disabled })
}

/// A label safe to give to `launchctl` as one argument.
fn valid_label(label: &str) -> bool {
    !label.is_empty() && label.len() <= 300 && !label.starts_with('-') && !label.contains(['/', '\n', '\0'])
}

/// `"label" => disabled` lines of `launchctl print-disabled`: whether each is turned off.
pub fn parse_disabled(text: &str) -> HashMap<String, bool> {
    text.lines()
        .filter_map(|line| {
            let (label, state) = line.trim().split_once(" => ")?;
            let label = label.strip_prefix('"')?.strip_suffix('"')?;
            let off = match state.trim() {
                "disabled" | "true" => true,
                "enabled" | "false" => false,
                _ => return None,
            };
            Some((label.to_string(), off))
        })
        .collect()
}

/// The process of each running job, from `launchctl list`.
pub fn parse_list(text: &str) -> HashMap<String, i32> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let pid = fields.next()?.parse().ok()?;
            fields.next()?;
            Some((fields.next()?.to_string(), pid))
        })
        .collect()
}

/// One entry of the background record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Background {
    pub label: String,
    pub kind: i64,
    pub disposition: i64,
    pub name: Option<String>,
    pub developer: Option<String>,
}

/// The entries of the record that belong to `user` (its UUID without hyphens) or to the whole Mac. It is an archive of
/// objects that point to each other by number.
pub fn parse_background(bytes: &[u8], user: &str) -> Option<Vec<Background>> {
    use plist::{Dictionary, Value};
    let archive = Value::from_reader(std::io::Cursor::new(bytes)).ok()?.into_dictionary()?;
    let objects = archive.get("$objects")?.as_array()?;
    let get = |value: &Value| -> Option<&Value> {
        match value {
            Value::Uid(uid) => objects.get(usize::try_from(uid.get()).ok()?),
            _ => None,
        }
    };
    let dict = |value: &Value| -> Option<&Dictionary> { get(value)?.as_dictionary() };
    let list = |value: &Value| -> Vec<Value> {
        dict(value).and_then(|d| d.get("NS.objects")).and_then(Value::as_array).cloned().unwrap_or_default()
    };
    let store = dict(archive.get("$top")?.as_dictionary()?.get("store")?)?;
    let by_user = dict(store.get("itemsByUserIdentifier")?)?;
    let (users, items) = (by_user.get("NS.keys")?.as_array()?, by_user.get("NS.objects")?.as_array()?);
    let mut out = Vec::new();
    for (key, entries) in users.iter().zip(items) {
        let Some(owner) = get(key).and_then(Value::as_string) else { continue };
        let owner = owner.replace('-', "");
        // The system's own entries are filed under identifiers that start this way.
        if !owner.eq_ignore_ascii_case(user) && !owner.to_ascii_uppercase().starts_with("FFFFEEEE") {
            continue;
        }
        for entry in list(entries) {
            let Some(item) = dict(&entry) else { continue };
            let text = |key: &str| {
                let value = item.get(key)?;
                get(value)?.as_string().filter(|s| *s != "$null").map(str::to_string)
            };
            let number = |key: &str| item.get(key).and_then(Value::as_signed_integer);
            let (Some(identifier), Some(kind), Some(disposition)) =
                (text("identifier"), number("type"), number("disposition"))
            else {
                continue;
            };
            // The identifier starts with the type, as in `8.com.example.agent`.
            let label = identifier.split_once('.').map_or(identifier.as_str(), |(_, rest)| rest).to_string();
            out.push(Background { label, kind, disposition, name: text("name"), developer: text("developerName") });
        }
    }
    Some(out)
}

#[link(name = "System", kind = "dylib")]
unsafe extern "C" {
    fn mbr_uid_to_uuid(uid: u32, uuid: *mut u8) -> i32;
}

fn user_uuid(uid: u32) -> Option<String> {
    let mut bytes = [0u8; 16];
    // SAFETY: `uuid_t` is 16 bytes, which `bytes` holds.
    let rc = unsafe { mbr_uid_to_uuid(uid, bytes.as_mut_ptr()) };
    (rc == 0).then(|| bytes.iter().map(|b| format!("{b:02X}")).collect())
}

fn uid() -> u32 {
    // SAFETY: getuid takes no arguments and cannot fail.
    unsafe { libc::getuid() }
}

fn read_limited(path: &Path, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The record of the newest format on this Mac.
fn background(user: &str) -> Vec<Background> {
    let newest = std::fs::read_dir(BACKGROUND).ok().and_then(|entries| {
        entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "btm"))
            .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
    });
    newest
        .and_then(|path| read_limited(&path, MAX_BACKGROUND))
        .and_then(|bytes| parse_background(&bytes, user))
        .unwrap_or_default()
}

fn jobs(folder: &Path) -> Vec<(PathBuf, Job)> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut out: Vec<(PathBuf, Job)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "plist"))
        .take(MAX_FILES)
        .filter_map(|p| read_limited(&p, MAX_PLIST).and_then(|b| parse_job(&b)).map(|job| (p, job)))
        .collect();
    out.sort_by(|a, b| a.1.label.cmp(&b.1.label));
    out
}

fn developer(program: &str) -> Option<String> {
    match signer_of(Path::new(program))? {
        Signer::Developer(name) => Some(name),
        Signer::Apple => Some("Apple".to_string()),
        _ => None,
    }
}

/// A shell or interpreter runs many jobs, so its path does not say which process is this one.
fn shared_program(program: &str) -> bool {
    ["/bin/", "/usr/bin/", "/usr/sbin/", "/sbin/"].iter().any(|p| program.starts_with(p))
}

/// What the sources say, put together. Kept apart from the reading so it can be tested.
struct Sources {
    /// The person's agents, everyone's agents and the daemons.
    mine: Vec<(PathBuf, Job)>,
    agents: Vec<(PathBuf, Job)>,
    daemons: Vec<(PathBuf, Job)>,
    off_user: HashMap<String, bool>,
    off_system: HashMap<String, bool>,
    background: Vec<Background>,
}

fn assemble(sources: Sources) -> Vec<StartupItem> {
    let Sources { mine, agents, daemons, off_user, off_system, background } = sources;
    let record =
        |label: &str| background.iter().find(|b| b.label == label && b.kind & (AGENT | DAEMON | LOGIN_ITEM) != 0);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let folders = [
        (mine, StartupKind::Agent, &off_user, true),
        (agents, StartupKind::Agent, &off_user, false),
        (daemons, StartupKind::Daemon, &off_system, false),
    ];
    for (jobs, kind, off, own) in folders {
        for (path, job) in jobs {
            if !seen.insert((kind, job.label.clone())) {
                continue;
            }
            let entry = record(&job.label);
            let blocked = entry.is_some_and(|b| b.disposition & ALLOWED == 0);
            let turned_off = off.get(&job.label).copied().unwrap_or(job.disabled);
            let name = entry.and_then(|b| b.name.clone()).filter(|n| !["sh", "bash", "zsh"].contains(&n.as_str()));
            out.push(StartupItem {
                name: name.unwrap_or_else(|| job.label.clone()),
                developer: entry.and_then(|b| b.developer.clone()).filter(|d| d != "Unknown Developer"),
                label: job.label,
                kind,
                file: path.to_str().map(str::to_string),
                program: job.program,
                enabled: !turned_off && !blocked,
                blocked,
                can_toggle: own && !blocked,
                memory_bytes: None,
            });
        }
    }
    // What has no property list in those folders: login items, and agents an app carries inside itself.
    for b in &background {
        let kind = if b.kind & LOGIN_ITEM != 0 {
            StartupKind::LoginItem
        } else if b.kind & LEGACY == 0 && b.kind & AGENT != 0 {
            StartupKind::Agent
        } else if b.kind & LEGACY == 0 && b.kind & DAEMON != 0 {
            StartupKind::Daemon
        } else {
            continue;
        };
        if !seen.insert((kind, b.label.clone())) {
            continue;
        }
        let blocked = b.disposition & ALLOWED == 0;
        out.push(StartupItem {
            label: b.label.clone(),
            name: b.name.clone().unwrap_or_else(|| b.label.clone()),
            kind,
            file: None,
            program: None,
            developer: b.developer.clone().filter(|d| d != "Unknown Developer"),
            enabled: b.disposition & ENABLED != 0 && !blocked,
            blocked,
            can_toggle: false,
            memory_bytes: None,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.label.cmp(&b.label)));
    out
}

fn launchctl(args: &[&str]) -> Option<String> {
    crate::command::output(LAUNCHCTL, args, WAIT, 4 * 1024 * 1024)
}

fn read_sources(home: &Path) -> Sources {
    let uid = uid();
    let disabled = |domain: &str| launchctl(&["print-disabled", domain]).map(|t| parse_disabled(&t));
    Sources {
        mine: jobs(&home.join("Library/LaunchAgents")),
        agents: jobs(Path::new("/Library/LaunchAgents")),
        daemons: jobs(Path::new("/Library/LaunchDaemons")),
        off_user: disabled(&format!("gui/{uid}")).unwrap_or_default(),
        off_system: disabled("system").unwrap_or_default(),
        background: user_uuid(uid).map(|u| background(&u)).unwrap_or_default(),
    }
}

/// Everything that opens with the Mac for this person, by name.
pub fn startup_items(home: &Path) -> Vec<StartupItem> {
    let mut items = assemble(read_sources(home));
    let running = launchctl(&["list"]).map(|t| parse_list(&t)).unwrap_or_default();
    let processes = process::read_all().unwrap_or_default();
    let paths: Vec<(Option<String>, u64)> =
        processes.iter().map(|p| (process::executable_path(p.pid), p.footprint)).collect();
    for item in &mut items {
        let by_label = running.get(&item.label).filter(|_| item.kind != StartupKind::Daemon);
        item.memory_bytes = match (by_label, &item.program) {
            (Some(pid), _) => processes.iter().find(|p| p.pid == *pid).map(|p| p.footprint),
            (None, Some(program)) if !shared_program(program) => {
                paths.iter().find(|(path, _)| path.as_deref() == Some(program)).map(|(_, bytes)| *bytes)
            }
            _ => None,
        };
        if item.developer.is_none() {
            item.developer = item.program.as_deref().filter(|p| !shared_program(p)).and_then(developer);
        }
    }
    items
}

fn run(args: &[&str]) -> bool {
    Command::new(LAUNCHCTL)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Turns one of the person's own agents on or off, now and for the next starts. Only the label is taken from the
/// caller: the item is read again, and anything else is refused.
pub fn set_startup_enabled(home: &Path, label: &str, on: bool) -> Result<(), String> {
    let item = assemble(read_sources(home))
        .into_iter()
        .find(|i| i.label == label && i.can_toggle)
        .ok_or("Only your own agents can be turned off and on here.")?;
    let domain = format!("gui/{}", uid());
    let service = format!("{domain}/{}", item.label);
    if on {
        if !run(&["enable", &service]) {
            return Err("macOS did not turn it on.".to_string());
        }
        // Already loaded is as good as loading it.
        let file = item.file.ok_or("It has no property list to load.")?;
        if !run(&["bootstrap", &domain, &file]) && !run(&["print", &service]) {
            return Err("It is on for the next start, but macOS could not start it now.".to_string());
        }
    } else {
        if !run(&["disable", &service]) {
            return Err("macOS did not turn it off.".to_string());
        }
        // Not loaded is as good as unloading it.
        if !run(&["bootout", &service]) && run(&["print", &service]) {
            return Err("It will not open again, but it could not be stopped now.".to_string());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(label: &str) -> (PathBuf, Job) {
        (PathBuf::from(format!("/x/{label}.plist")), Job { label: label.into(), program: None, disabled: false })
    }

    fn entry(label: &str, kind: i64, disposition: i64) -> Background {
        Background { label: label.into(), kind, disposition, name: Some(format!("{label} name")), developer: None }
    }

    fn sources() -> Sources {
        Sources {
            mine: vec![job("mine.on"), job("mine.off"), job("mine.blocked")],
            agents: vec![job("shared.agent")],
            daemons: vec![job("a.daemon")],
            off_user: HashMap::from([("mine.off".into(), true)]),
            off_system: HashMap::new(),
            background: vec![
                entry("mine.blocked", LEGACY | AGENT, ENABLED),
                entry("com.example.helper", LOGIN_ITEM, ENABLED | ALLOWED),
                entry("com.example.inside", AGENT, ENABLED | ALLOWED),
                entry("com.example.app", 0x2, ENABLED | ALLOWED),
            ],
        }
    }

    #[test]
    fn only_the_persons_own_agents_can_be_toggled() {
        let items = assemble(sources());
        let by = |label: &str| items.iter().find(|i| i.label == label).unwrap();
        assert_eq!(items.len(), 7, "a registered app is not a startup item: {items:?}");
        assert!(by("mine.on").enabled && by("mine.on").can_toggle);
        assert!(!by("mine.off").enabled && by("mine.off").can_toggle);
        let blocked = by("mine.blocked");
        assert!(blocked.blocked && !blocked.enabled && !blocked.can_toggle);
        assert!(!by("shared.agent").can_toggle && !by("a.daemon").can_toggle);
        assert_eq!(by("com.example.helper").kind, StartupKind::LoginItem);
        assert_eq!(by("com.example.inside").name, "com.example.inside name");
    }

    #[test]
    fn reads_what_launchctl_prints() {
        let off =
            parse_disabled("disabled services = {\n\t\"a.b\" => disabled\n\t\"c d\" => enabled\n\t\"e\" => true\n}");
        assert_eq!(off, HashMap::from([("a.b".into(), true), ("c d".into(), false), ("e".into(), true)]));
        let running = parse_list("PID\tStatus\tLabel\n460\t0\ta.b\n-\t0\tc.d\n");
        assert_eq!(running, HashMap::from([("a.b".into(), 460)]));
    }

    #[test]
    fn reads_a_job_and_refuses_a_label_that_could_be_something_else() {
        let plist = |label: &str| {
            format!(
                "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Label</key><string>{label}</string>\
                 <key>ProgramArguments</key><array><string>/opt/x/run</string><string>-d</string></array></dict></plist>"
            )
        };
        let job = parse_job(plist("com.example.job").as_bytes()).unwrap();
        assert_eq!((job.program.as_deref(), job.disabled), (Some("/opt/x/run"), false));
        for bad in ["-w", "a/b", ""] {
            assert_eq!(parse_job(plist(bad).as_bytes()), None, "{bad}");
        }
        assert_eq!(parse_job(b"not a plist"), None);
    }

    #[test]
    fn a_record_in_another_shape_says_nothing() {
        assert_eq!(parse_background(b"garbage", "00"), None);
        let other = "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>a</key><string>b</string></dict></plist>";
        assert_eq!(parse_background(other.as_bytes(), "00"), None);
    }

    #[test]
    fn something_that_is_not_the_persons_agent_is_refused() {
        let empty = std::env::temp_dir().join("macmetry-no-such-home");
        assert!(set_startup_enabled(&empty, "com.apple.Finder", false).is_err());
    }

    /// Reads this Mac's real record; run by hand.
    #[test]
    #[ignore]
    fn live_startup_items() {
        let home = PathBuf::from(std::env::var("HOME").unwrap());
        let items = startup_items(&home);
        for i in &items {
            println!(
                "{:?} on={} blocked={} toggle={} mem={:?} dev={:?} {}",
                i.kind, i.enabled, i.blocked, i.can_toggle, i.memory_bytes, i.developer, i.name
            );
        }
        assert!(!items.is_empty());
    }

    /// Turns a real agent off and on again. Run by hand with `MACMETRY_TEST_AGENT` naming one made for this.
    #[test]
    #[ignore]
    fn live_toggle_of_a_test_agent() {
        let home = PathBuf::from(std::env::var("HOME").unwrap());
        let label = std::env::var("MACMETRY_TEST_AGENT").expect("the label of a test agent");
        let state = || startup_items(&home).into_iter().find(|i| i.label == label).expect("the agent is listed");
        for on in [false, true] {
            set_startup_enabled(&home, &label, on).unwrap();
            let now = state();
            println!("on={on}: enabled={} memory={:?}", now.enabled, now.memory_bytes);
            assert_eq!((now.enabled, now.memory_bytes.is_some()), (on, on));
        }
    }
}
