//! Ending processes a person chose, and only those.
//!
//! It takes two steps. [`Quitter::plan`] checks each pid against the protection rules and returns a single-use token
//! tied to each process's pid **and start time**. [`Quitter::confirm`] takes that token and checks everything again
//! just before anything is signalled, so a pid the system gave to another program in the meantime is left alone.
//! Forcing is only allowed for processes that were first asked to quit.

use crate::process::{ProcessCounters, read_one};
use macmetry_core::bundle_of;
use serde::Serialize;
use std::collections::HashSet;
use std::io::Read;
use std::time::{Duration, Instant};

/// How long a plan can be confirmed.
pub const TOKEN_LIFE: Duration = Duration::from_secs(60);
/// The most processes one plan can hold.
const MAX_TARGETS: usize = 256;

/// Why a process is not ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// Part of macOS, or something the desktop depends on.
    System,
    /// macmetry itself.
    Itself,
    /// It has exited, or belongs to another user.
    NotYours,
    /// Forcing was asked for before asking it to quit.
    NotAsked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Target {
    pub pid: i32,
    #[serde(skip)]
    start: u64,
    pub name: String,
    /// The main program of an app, which can be asked to quit the way the Dock does.
    pub app: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Refused {
    pub pid: i32,
    pub name: Option<String>,
    pub reason: Refusal,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    /// Empty when nothing can be ended.
    pub token: String,
    pub force: bool,
    pub targets: Vec<Target>,
    pub refused: Vec<Refused>,
}

/// Who is doing the ending.
#[derive(Debug, Clone)]
pub struct Me {
    pub pid: i32,
    pub uid: u32,
    pub path: Option<String>,
}

impl Me {
    pub fn current() -> Self {
        let pid = std::process::id() as i32;
        // SAFETY: getuid has no preconditions and cannot fail.
        let uid = unsafe { libc::getuid() };
        Self { pid, uid, path: crate::process::executable_path(pid) }
    }
}

/// The programs under these folders belong to macOS. Apps that ship in the sealed system volume are a person's own
/// to quit, so they are excepted.
fn is_system_path(path: &str) -> bool {
    let apps =
        path.starts_with("/System/Applications/") || (path.starts_with("/System/") && path.contains("/Cryptexes/App/"));
    let system = ["/System/", "/usr/", "/bin/", "/sbin/", "/Library/Apple/"].iter().any(|p| path.starts_with(p));
    system && !apps && !path.starts_with("/usr/local/")
}

/// Whether the program is the one an app opens with, not one of its helpers.
fn is_app_program(path: &str) -> bool {
    bundle_of(path)
        .and_then(|bundle| path.strip_prefix(bundle))
        .and_then(|rest| rest.strip_prefix("/Contents/MacOS/"))
        .is_some_and(|program| !program.contains('/'))
}

fn refusal(me: &Me, process: &ProcessCounters) -> Option<Refusal> {
    if process.pid <= 1 {
        return Some(Refusal::System);
    }
    let path = process.path.as_deref();
    let my_bundle = me.path.as_deref().and_then(bundle_of);
    if process.pid == me.pid
        || (path.is_some() && path == me.path.as_deref())
        || (my_bundle.is_some() && path.and_then(bundle_of) == my_bundle)
    {
        return Some(Refusal::Itself);
    }
    if process.uid != me.uid {
        return Some(Refusal::NotYours);
    }
    // A program whose place cannot be read cannot be shown to be safe.
    let Some(path) = path else { return Some(Refusal::System) };
    if is_system_path(path) || matches!(process.name.as_str(), "Finder" | "Dock" | "loginwindow" | "WindowServer") {
        return Some(Refusal::System);
    }
    None
}

fn token() -> std::io::Result<String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

type Lookup = fn(i32) -> Option<ProcessCounters>;

pub struct Quitter {
    me: Me,
    find: Lookup,
    pending: Option<(Plan, Instant)>,
    /// The processes already asked to quit, by pid and start time.
    asked: HashSet<(i32, u64)>,
}

impl Quitter {
    pub fn new() -> Self {
        Self::with(Me::current(), read_one)
    }

    fn with(me: Me, find: Lookup) -> Self {
        Self { me, find, pending: None, asked: HashSet::new() }
    }

    /// Checks the chosen processes and returns what would be ended. It replaces any earlier plan.
    pub fn plan(&mut self, pids: &[i32], force: bool) -> Result<Plan, String> {
        self.pending = None;
        if pids.is_empty() || pids.len() > MAX_TARGETS {
            return Err(format!("Choose between 1 and {MAX_TARGETS} processes."));
        }
        let mut targets: Vec<Target> = Vec::new();
        let mut refused = Vec::new();
        for &pid in pids {
            if targets.iter().any(|t| t.pid == pid) {
                continue;
            }
            let Some(process) = (self.find)(pid) else {
                refused.push(Refused { pid, name: None, reason: Refusal::NotYours });
                continue;
            };
            let reason = refusal(&self.me, &process)
                .or_else(|| (force && !self.asked.contains(&process.key())).then_some(Refusal::NotAsked));
            match reason {
                Some(reason) => refused.push(Refused { pid, name: Some(process.name), reason }),
                None => targets.push(Target {
                    pid,
                    start: process.start,
                    app: process.path.as_deref().is_some_and(is_app_program),
                    name: process.name,
                }),
            }
        }
        let token = if targets.is_empty() { String::new() } else { token().map_err(|e| e.to_string())? };
        let plan = Plan { token, force, targets, refused };
        if !plan.targets.is_empty() {
            self.pending = Some((plan.clone(), Instant::now()));
        }
        Ok(plan)
    }

    /// Takes the plan with this token, which works once, and returns the processes that are still the same ones, with
    /// whether to force them.
    pub fn confirm(&mut self, token: &str) -> Result<(Vec<Target>, bool), String> {
        let again = || "Confirm again.".to_string();
        let (plan, made) = self.pending.take().ok_or_else(again)?;
        if plan.token != token || made.elapsed() > TOKEN_LIFE {
            return Err(again());
        }
        let targets: Vec<Target> = plan
            .targets
            .into_iter()
            .filter(|t| (self.find)(t.pid).is_some_and(|now| now.start == t.start && refusal(&self.me, &now).is_none()))
            .collect();
        self.asked.extend(targets.iter().map(|t| (t.pid, t.start)));
        Ok((targets, plan.force))
    }
}

impl Default for Quitter {
    fn default() -> Self {
        Self::new()
    }
}

/// Which signal to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Terminate,
    Kill,
}

/// Sends a signal to one process. Never to a group, and never to pid 0 or 1.
pub fn signal(target: &Target, signal: Signal) -> Result<(), String> {
    if target.pid <= 1 {
        return Err("That process is protected.".into());
    }
    let number = match signal {
        Signal::Terminate => libc::SIGTERM,
        Signal::Kill => libc::SIGKILL,
    };
    // SAFETY: kill takes plain integers; a positive pid addresses exactly one process.
    let sent = unsafe { libc::kill(target.pid, number) };
    if sent == 0 { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static TABLE: RefCell<HashMap<i32, ProcessCounters>> = RefCell::new(HashMap::new());
    }

    fn put(pid: i32, start: u64, uid: u32, path: &str) {
        let name = path.rsplit('/').next().unwrap_or_default().to_string();
        let process = ProcessCounters { pid, start, uid, name, path: Some(path.into()), ..Default::default() };
        TABLE.with(|t| t.borrow_mut().insert(pid, process));
    }

    fn fake(pid: i32) -> Option<ProcessCounters> {
        TABLE.with(|t| t.borrow().get(&pid).cloned())
    }

    fn quitter() -> Quitter {
        let me = Me { pid: 50, uid: 501, path: Some("/Applications/macmetry.app/Contents/MacOS/macmetry".into()) };
        Quitter::with(me, fake)
    }

    fn reason(q: &mut Quitter, pid: i32) -> Option<Refusal> {
        q.plan(&[pid], false).unwrap().refused.first().map(|r| r.reason)
    }

    #[test]
    fn protected_processes_are_refused() {
        put(1, 1, 501, "/sbin/launchd");
        put(2, 1, 501, "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder");
        put(3, 1, 501, "/usr/libexec/something");
        put(4, 1, 0, "/Applications/A.app/Contents/MacOS/A");
        put(50, 1, 501, "/Applications/macmetry.app/Contents/MacOS/macmetry");
        put(51, 1, 501, "/Applications/macmetry.app/Contents/MacOS/macmetry-mcp");
        put(5, 1, 501, "/opt/Dock");
        let mut q = quitter();
        for (pid, expected) in [(1, Refusal::System), (2, Refusal::System), (3, Refusal::System), (5, Refusal::System)]
        {
            assert_eq!(reason(&mut q, pid), Some(expected), "{pid}");
        }
        assert_eq!(reason(&mut q, 4), Some(Refusal::NotYours));
        assert_eq!(reason(&mut q, 50), Some(Refusal::Itself));
        assert_eq!(reason(&mut q, 51), Some(Refusal::Itself));
        assert_eq!(reason(&mut q, 999), Some(Refusal::NotYours));
        let plan = q.plan(&[1], false).unwrap();
        assert!(plan.token.is_empty(), "nothing to confirm");
        assert!(q.confirm("").is_err());
    }

    #[test]
    fn a_persons_own_apps_and_tools_can_be_ended() {
        for (pid, path) in [
            (10, "/Applications/A.app/Contents/MacOS/A"),
            (11, "/System/Applications/Calculator.app/Contents/MacOS/Calculator"),
            (12, "/System/Volumes/Preboot/Cryptexes/App/System/Applications/Safari.app/Contents/MacOS/Safari"),
            (13, "/usr/local/bin/node"),
            (14, "/Applications/A.app/Contents/Frameworks/H.app/Contents/MacOS/H"),
        ] {
            put(pid, 1, 501, path);
        }
        let plan = quitter().plan(&[10, 11, 12, 13, 14, 10], false).unwrap();
        assert!(plan.refused.is_empty(), "{:?}", plan.refused);
        assert_eq!(plan.targets.iter().map(|t| t.app).collect::<Vec<_>>(), [true, true, true, false, false]);
    }

    #[test]
    fn a_token_works_once_and_only_the_latest_one() {
        put(10, 1, 501, "/usr/local/bin/node");
        let mut q = quitter();
        let old = q.plan(&[10], false).unwrap().token;
        let new = q.plan(&[10], false).unwrap().token;
        assert_ne!(old, new);
        assert!(q.confirm(&old).is_err(), "replaced, and a wrong token spends the plan");
        assert!(q.confirm(&new).is_err());
        let token = q.plan(&[10], false).unwrap().token;
        assert_eq!(q.confirm(&token).unwrap().0.len(), 1);
        assert!(q.confirm(&token).is_err(), "used");
    }

    #[test]
    fn an_old_token_is_refused() {
        put(10, 1, 501, "/usr/local/bin/node");
        let mut q = quitter();
        let token = q.plan(&[10], false).unwrap().token;
        if let Some(pending) = q.pending.as_mut() {
            pending.1 = Instant::now().checked_sub(TOKEN_LIFE + Duration::from_secs(1)).expect("uptime");
        }
        assert!(q.confirm(&token).is_err());
    }

    #[test]
    fn a_pid_given_to_another_process_is_left_alone() {
        put(10, 1, 501, "/usr/local/bin/node");
        let mut q = quitter();
        let token = q.plan(&[10], false).unwrap().token;
        put(10, 2, 501, "/usr/local/bin/node");
        assert!(q.confirm(&token).unwrap().0.is_empty());
    }

    #[test]
    fn forcing_needs_an_earlier_request() {
        put(10, 1, 501, "/usr/local/bin/node");
        let mut q = quitter();
        assert_eq!(q.plan(&[10], true).unwrap().refused[0].reason, Refusal::NotAsked);
        let token = q.plan(&[10], false).unwrap().token;
        q.confirm(&token).unwrap();
        let token = q.plan(&[10], true).unwrap().token;
        assert!(q.confirm(&token).unwrap().1);
        put(10, 2, 501, "/usr/local/bin/node");
        assert_eq!(q.plan(&[10], true).unwrap().refused[0].reason, Refusal::NotAsked, "a new process was not asked");
    }

    #[test]
    fn a_real_child_is_asked_and_ends() {
        let mut child = std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let pid = child.id() as i32;
        let found = read_one(pid).expect("our child can be read");
        // /bin/sleep is part of macOS, so the rules refuse it, and the signal is checked on its own.
        assert_eq!(Quitter::new().plan(&[pid], false).unwrap().refused[0].reason, Refusal::System);
        signal(&Target { pid, start: found.start, name: found.name, app: false }, Signal::Terminate).unwrap();
        assert!(!child.wait().unwrap().success());
    }
}
