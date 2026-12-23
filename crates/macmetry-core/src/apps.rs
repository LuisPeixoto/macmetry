//! Which app a process belongs to, and adding an app's processes together.

use crate::model::ProcessSample;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The outermost `.app` a path is inside, so a helper counts as the app it works for.
pub fn bundle_of(path: &str) -> Option<&str> {
    path.find(".app/").map(|at| &path[..at + 4])
}

/// The name of that app, for example `Google Chrome`.
pub fn app_of(path: &str) -> Option<&str> {
    let bundle = bundle_of(path)?;
    bundle.rsplit('/').next()?.strip_suffix(".app").filter(|n| !n.is_empty())
}

/// The processes of one app, or one program that is not an app, added together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AppGroup {
    /// The app's name, or the executable's when it is not part of an app.
    pub name: String,
    pub is_app: bool,
    /// The process that uses the most CPU, which stands for the group.
    pub pid: i32,
    pub processes: u32,
    pub cpu_pct: f64,
    pub memory_bytes: u64,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub wakeups_per_s: f64,
    pub threads: u32,
}

/// Adds the processes of each app together, busiest by CPU first (name breaks ties). A process outside any app is its
/// own group, shared with others of the same name.
pub fn group_by_app(processes: &[ProcessSample]) -> Vec<AppGroup> {
    let mut index: HashMap<(bool, &str), usize> = HashMap::new();
    let mut groups: Vec<(AppGroup, f64)> = Vec::new();
    for p in processes {
        let (is_app, name) = match &p.app {
            Some(app) => (true, app.as_str()),
            None => (false, p.name.as_str()),
        };
        let at = *index.entry((is_app, name)).or_insert_with(|| {
            groups.push((AppGroup { name: name.to_string(), is_app, pid: p.pid, ..Default::default() }, -1.0));
            groups.len() - 1
        });
        let (group, busiest) = &mut groups[at];
        if p.cpu_pct > *busiest {
            (group.pid, *busiest) = (p.pid, p.cpu_pct);
        }
        group.processes += 1;
        group.cpu_pct += p.cpu_pct;
        group.memory_bytes = group.memory_bytes.saturating_add(p.memory_bytes);
        group.disk_read_bps += p.disk_read_bps;
        group.disk_write_bps += p.disk_write_bps;
        group.wakeups_per_s += p.wakeups_per_s;
        group.threads = group.threads.saturating_add(p.threads);
    }
    let mut out: Vec<AppGroup> = groups.into_iter().map(|(g, _)| g).collect();
    out.sort_by(|a, b| b.cpu_pct.total_cmp(&a.cpu_pct).then_with(|| a.name.cmp(&b.name)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: i32, name: &str, app: Option<&str>, cpu: f64, memory: u64) -> ProcessSample {
        ProcessSample {
            pid,
            name: name.into(),
            app: app.map(Into::into),
            cpu_pct: cpu,
            memory_bytes: memory,
            ..Default::default()
        }
    }

    #[test]
    fn a_helper_belongs_to_the_outer_app() {
        let path = "/Applications/Browser.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper";
        assert_eq!(bundle_of(path), Some("/Applications/Browser.app"));
        assert_eq!(app_of(path), Some("Browser"));
        assert_eq!(app_of("/usr/sbin/cfprefsd"), None);
        assert_eq!(app_of("/x/.app/y"), None, "an empty name is no app");
    }

    #[test]
    fn adds_an_apps_processes_and_names_the_busiest() {
        let groups = group_by_app(&[
            p(1, "Browser", Some("Browser"), 2.0, 100),
            p(2, "Helper", Some("Browser"), 9.0, 300),
            p(3, "zsh", None, 1.0, 10),
            p(4, "zsh", None, 1.0, 10),
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!((groups[0].name.as_str(), groups[0].processes, groups[0].pid), ("Browser", 2, 2));
        assert_eq!((groups[0].cpu_pct, groups[0].memory_bytes), (11.0, 400));
        assert_eq!((groups[1].name.as_str(), groups[1].is_app, groups[1].processes), ("zsh", false, 2));
    }

    #[test]
    fn an_app_and_a_program_of_the_same_name_stay_apart() {
        let groups = group_by_app(&[p(1, "node", None, 1.0, 1), p(2, "x", Some("node"), 1.0, 1)]);
        assert_eq!(groups.len(), 2);
        assert!(group_by_app(&[]).is_empty());
    }
}
