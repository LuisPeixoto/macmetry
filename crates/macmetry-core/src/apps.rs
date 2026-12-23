//! Which app a process belongs to, and adding an app's processes together.

use crate::model::ProcessSample;
use crate::processes::ProcessSort;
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
    /// The power of the processes that report it added up; `None` when none does.
    pub power_w: Option<f64>,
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
        if let Some(watts) = p.power_w {
            *group.power_w.get_or_insert(0.0) += watts;
        }
    }
    let mut out: Vec<AppGroup> = groups.into_iter().map(|(g, _)| g).collect();
    out.sort_by(|a, b| b.cpu_pct.total_cmp(&a.cpu_pct).then_with(|| a.name.cmp(&b.name)));
    out
}

/// Sorts groups by the same keys as processes. A group has no CPU time of its own, so that one orders by CPU.
pub fn sort_groups(groups: &mut [AppGroup], by: ProcessSort) {
    groups.sort_by(|a, b| {
        let order = match by {
            ProcessSort::Cpu | ProcessSort::CpuTime => b.cpu_pct.total_cmp(&a.cpu_pct),
            ProcessSort::Memory => b.memory_bytes.cmp(&a.memory_bytes),
            ProcessSort::DiskRead => b.disk_read_bps.total_cmp(&a.disk_read_bps),
            ProcessSort::DiskWrite => b.disk_write_bps.total_cmp(&a.disk_write_bps),
            ProcessSort::Wakeups => b.wakeups_per_s.total_cmp(&a.wakeups_per_s),
            ProcessSort::Threads => b.threads.cmp(&a.threads),
            ProcessSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        };
        order.then_with(|| a.name.cmp(&b.name))
    });
}

/// What one app used over one interval, ready to be stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppReading {
    pub name: String,
    pub cpu_pct: f64,
    pub memory_bytes: u64,
    /// Bytes read and written during the interval.
    pub read_bytes: u64,
    pub written_bytes: u64,
    /// Energy used during the interval, in joules, where the Mac counts it.
    #[serde(default)]
    pub energy_j: Option<f64>,
}

/// How many apps are kept by each measure. A recording is meant to say who was heavy, not to list everything.
const BY_CPU: usize = 15;
const BY_MEMORY: usize = 15;
const BY_DISK: usize = 10;
const BY_POWER: usize = 10;

/// One thing to rank apps by.
type Measure = fn(&AppGroup) -> f64;

/// The apps worth remembering from the processes of an interval of `seconds`: the heaviest by CPU, by memory and by
/// disk traffic and by power where the Mac counts it, without repeats. An app that used nothing at all is not kept.
pub fn heaviest_apps(processes: &[ProcessSample], seconds: f64) -> Vec<AppReading> {
    let groups = group_by_app(processes);
    let mut picked: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    let measures: [(Measure, usize); 5] = [
        (|g| g.cpu_pct, BY_CPU),
        (|g| g.memory_bytes as f64, BY_MEMORY),
        (|g| g.disk_write_bps, BY_DISK),
        (|g| g.disk_read_bps, BY_DISK),
        (|g| g.power_w.unwrap_or(0.0), BY_POWER),
    ];
    for (measure, count) in measures {
        let mut order: Vec<usize> = (0..groups.len()).filter(|&i| measure(&groups[i]) > 0.0).collect();
        order.sort_by(|&a, &b| measure(&groups[b]).total_cmp(&measure(&groups[a])));
        picked.extend(order.into_iter().take(count));
    }
    let seconds = seconds.max(0.0);
    picked
        .into_iter()
        .map(|i| {
            let g = &groups[i];
            AppReading {
                name: g.name.clone(),
                cpu_pct: g.cpu_pct,
                memory_bytes: g.memory_bytes,
                read_bytes: (g.disk_read_bps * seconds) as u64,
                written_bytes: (g.disk_write_bps * seconds) as u64,
                energy_j: g.power_w.map(|w| w * seconds),
            }
        })
        .collect()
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
    fn power_is_added_up_only_where_it_is_reported() {
        let mut counted = p(1, "Browser", Some("Browser"), 2.0, 100);
        counted.power_w = Some(1.5);
        let mut helper = p(2, "Helper", Some("Browser"), 1.0, 100);
        helper.power_w = Some(0.5);
        let all = [counted, helper, p(3, "zsh", None, 1.0, 10)];
        let groups = group_by_app(&all);
        assert_eq!(groups.iter().map(|g| g.power_w).collect::<Vec<_>>(), [Some(2.0), None]);
        let readings = heaviest_apps(&all, 60.0);
        let browser = readings.iter().find(|r| r.name == "Browser").unwrap();
        assert_eq!(browser.energy_j, Some(120.0));
        assert_eq!(readings.iter().find(|r| r.name == "zsh").unwrap().energy_j, None, "unknown, not zero");
    }

    #[test]
    fn keeps_the_heaviest_by_each_measure_and_counts_bytes() {
        let mut all: Vec<ProcessSample> =
            (0..40).map(|i| p(i, &format!("busy{i}"), None, 50.0 - f64::from(i), 1_000)).collect();
        all.push(p(100, "hoarder", Some("Hoarder"), 0.0, 9_000_000));
        let mut writer = p(101, "writer", None, 0.0, 10);
        writer.disk_write_bps = 1_000.0;
        all.push(writer);
        let kept = heaviest_apps(&all, 60.0);
        assert!(kept.iter().any(|a| a.name == "Hoarder"));
        assert_eq!(kept.iter().find(|a| a.name == "writer").unwrap().written_bytes, 60_000);
        assert!(kept.len() < all.len(), "{}", kept.len());
        assert!(heaviest_apps(&[p(1, "idle", None, 0.0, 0)], 60.0).is_empty());
    }

    #[test]
    fn an_app_and_a_program_of_the_same_name_stay_apart() {
        let groups = group_by_app(&[p(1, "node", None, 1.0, 1), p(2, "x", Some("node"), 1.0, 1)]);
        assert_eq!(groups.len(), 2);
        assert!(group_by_app(&[]).is_empty());
    }
}
