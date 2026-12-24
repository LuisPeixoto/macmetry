//! "Why is my Mac slow?", answered from the current reading, what each app is using and what is usual. Rules of thumb,
//! not measurements of slowness: each finding says what was seen, so the person can judge it.

use crate::alerts::format_value;
use crate::apps::AppGroup;
use crate::baseline::Normal;
use crate::metric::Metric;
use crate::model::Snapshot;
use crate::units::format_bytes;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const GIB: f64 = (1u64 << 30) as f64;
/// CPU at or above this is busy whatever is usual; above [`CPU_UNUSUAL`] it is when it is twice the usual.
const CPU_BUSY: f64 = 80.0;
const CPU_UNUSUAL: f64 = 50.0;
/// Pages written out per second that mean the memory is being juggled with the disk.
const SWAPPING: f64 = 500.0;
const HEAVY_WRITES_BPS: f64 = 100.0 * 1024.0 * 1024.0;
/// An app is far from its own usual at this many times its median, and only when it is big enough to matter.
const APP_TIMES: f64 = 3.0;
const APP_CPU_FLOOR: f64 = 50.0;
const APP_MEMORY_FLOOR: f64 = GIB;
/// Thermal level from which the Mac is slowing itself down.
const HOT_LEVEL: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingCode {
    MemoryPressure,
    Swapping,
    CpuBusy,
    Throttling,
    DiskAlmostFull,
    HeavyWrites,
    AppMemoryUnusual,
    AppCpuUnusual,
    DriveFailing,
}

impl FindingCode {
    /// Whether quitting the named app can be expected to help.
    pub fn quitting_helps(self) -> bool {
        !matches!(self, Self::DiskAlmostFull | Self::DriveFailing)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    Serious,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub code: FindingCode,
    pub severity: Severity,
    /// The app behind it, when one stands out.
    pub app: Option<String>,
    /// The reading the finding is about, in the unit of its kind: percent, bytes or bytes per second.
    pub value: f64,
    pub normal: Option<f64>,
}

impl Finding {
    /// One sentence in English. The app translates from the code instead.
    pub fn headline(&self) -> String {
        let app = self.app.as_deref();
        let by = app.map(|a| format!(", mostly {a}")).unwrap_or_default();
        let name = app.unwrap_or("An app");
        let bytes = format_bytes(self.value.max(0.0) as u64);
        match self.code {
            FindingCode::MemoryPressure => format!("Memory is short{by}."),
            FindingCode::Swapping => format!("The Mac is moving memory to the disk and back{by}."),
            FindingCode::CpuBusy => format!("The processor is busy ({:.0}%){by}.", self.value),
            FindingCode::Throttling => format!("The Mac is slowing itself down to cool off{by}."),
            FindingCode::DiskAlmostFull => format!("The startup disk is almost full ({:.0}% free).", self.value),
            FindingCode::HeavyWrites => format!("A lot is being written to the disk ({bytes}/s){by}."),
            FindingCode::AppMemoryUnusual => format!("{name} holds {bytes} of memory, far more than it usually does."),
            FindingCode::AppCpuUnusual => {
                format!("{name} uses {:.0}% of CPU, far more than it usually does.", self.value)
            }
            FindingCode::DriveFailing => "A drive is predicted to fail.".to_string(),
        }
    }

    /// What can be done about it, in English.
    pub fn advice(&self) -> String {
        match (self.code, self.app.as_deref()) {
            (FindingCode::DriveFailing, _) => "Back up now and check the drive's health.".into(),
            (FindingCode::DiskAlmostFull, _) => "Free some space: the disk view shows what takes it.".into(),
            (_, Some(app)) => format!("Quit or restart {app} if you do not need it right now."),
            _ => "Close what you are not using.".into(),
        }
    }
}

/// A reading beside what is usual, shown so the findings can be checked.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    pub metric: Metric,
    pub now: f64,
    pub normal: Option<f64>,
}

impl Evidence {
    pub fn describe(&self) -> String {
        let usual = self.normal.map(|n| format!(" (usually {})", format_value(self.metric, n))).unwrap_or_default();
        format!("{}: {}{usual}", self.metric.label(), format_value(self.metric, self.now))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Diagnosis {
    /// The most serious first. Empty when nothing seems to be slowing the Mac.
    pub findings: Vec<Finding>,
    pub evidence: Vec<Evidence>,
    /// There is not yet enough history to know what is usual on this Mac.
    pub learning: bool,
}

/// What is known when the question is asked.
#[derive(Debug, Default)]
pub struct Context<'a> {
    pub snapshot: Snapshot,
    /// CPU averaged over the last minutes, so a passing spike is not the answer.
    pub cpu_recent: Option<f64>,
    pub normals: HashMap<Metric, Normal>,
    pub apps: &'a [AppGroup],
    /// Each app's usual CPU and memory, for those it is known.
    pub app_normals: HashMap<String, (Option<Normal>, Option<Normal>)>,
}

fn top(apps: &[AppGroup], by: impl Fn(&AppGroup) -> f64) -> Option<&AppGroup> {
    apps.iter().filter(|a| by(a) > 0.0).max_by(|a, b| by(a).total_cmp(&by(b)))
}

pub fn diagnose(context: &Context) -> Diagnosis {
    let snapshot = &context.snapshot;
    let read = |metric: Metric| metric.value(snapshot);
    let usual = |metric: Metric| context.normals.get(&metric).map(|n| n.median);
    let cpu = context.cpu_recent.or_else(|| read(Metric::CpuTotal));
    let apps = context.apps;
    let cpu_app = top(apps, |a| a.cpu_pct).map(|a| a.name.clone());
    let memory_app = top(apps, |a| a.memory_bytes as f64).map(|a| a.name.clone());

    let mut findings = Vec::new();
    let mut add = |code, severity, app: Option<String>, value: f64, normal: Option<f64>| {
        findings.push(Finding { code, severity, app, value, normal });
    };
    if read(Metric::DriveFailing).is_some_and(|n| n > 0.0) {
        add(FindingCode::DriveFailing, Severity::Serious, None, 1.0, None);
    }
    match read(Metric::MemoryPressure) {
        Some(level) if level >= 1.0 => {
            let severity = if level >= 2.0 { Severity::Serious } else { Severity::Warning };
            let used = read(Metric::MemoryUsedPct).unwrap_or(0.0);
            add(FindingCode::MemoryPressure, severity, memory_app.clone(), used, usual(Metric::MemoryUsedPct));
        }
        _ if read(Metric::PageOuts).is_some_and(|p| p >= SWAPPING) => {
            let swap = read(Metric::SwapUsed).unwrap_or(0.0);
            add(FindingCode::Swapping, Severity::Warning, memory_app.clone(), swap, usual(Metric::SwapUsed));
        }
        _ => {}
    }
    if let Some(cpu) = cpu {
        let unusual = cpu >= CPU_UNUSUAL
            && context.normals.get(&Metric::CpuTotal).is_some_and(|n| cpu >= 2.0 * n.median && cpu > n.high);
        if cpu >= CPU_BUSY || unusual {
            add(FindingCode::CpuBusy, Severity::Warning, cpu_app.clone(), cpu, usual(Metric::CpuTotal));
        }
    }
    if read(Metric::ThermalPressure).is_some_and(|l| l >= HOT_LEVEL) {
        add(FindingCode::Throttling, Severity::Serious, cpu_app.clone(), cpu.unwrap_or(0.0), None);
    }
    if let Some(free) = read(Metric::DiskFreePct).filter(|&f| f < 10.0) {
        let severity = if free < 5.0 { Severity::Serious } else { Severity::Warning };
        add(FindingCode::DiskAlmostFull, severity, None, free, None);
    }
    if let Some(bps) = read(Metric::DiskWriteBps).filter(|&b| b >= HEAVY_WRITES_BPS) {
        let writer = top(apps, |a| a.disk_write_bps).map(|a| a.name.clone());
        add(FindingCode::HeavyWrites, Severity::Warning, writer, bps, None);
    }
    // An app already named by another finding is not listed twice.
    for app in apps {
        if findings.iter().any(|f| f.app.as_deref() == Some(app.name.as_str())) {
            continue;
        }
        let Some((cpu_normal, memory_normal)) = context.app_normals.get(&app.name) else { continue };
        let memory = app.memory_bytes as f64;
        let far = |now: f64, floor: f64, normal: &Option<Normal>| {
            normal.filter(|n| now >= floor && now >= APP_TIMES * n.median && now > n.high).map(|n| n.median)
        };
        if let Some(median) = far(memory, APP_MEMORY_FLOOR, memory_normal) {
            findings.push(Finding {
                code: FindingCode::AppMemoryUnusual,
                severity: Severity::Warning,
                app: Some(app.name.clone()),
                value: memory,
                normal: Some(median),
            });
        } else if let Some(median) = far(app.cpu_pct, APP_CPU_FLOOR, cpu_normal) {
            findings.push(Finding {
                code: FindingCode::AppCpuUnusual,
                severity: Severity::Warning,
                app: Some(app.name.clone()),
                value: app.cpu_pct,
                normal: Some(median),
            });
        }
    }
    findings.sort_by_key(|f| std::cmp::Reverse(f.severity));

    let evidence = [
        Metric::CpuTotal,
        Metric::MemoryUsedPct,
        Metric::MemoryPressure,
        Metric::SwapUsed,
        Metric::TempMax,
        Metric::DiskFreePct,
    ]
    .into_iter()
    .filter_map(|metric| {
        let now = if metric == Metric::CpuTotal { cpu } else { read(metric) };
        Some(Evidence { metric, now: now?, normal: usual(metric) })
    })
    .collect();
    Diagnosis { findings, evidence, learning: context.normals.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Memory, MemoryPressure, ThermalPressure};

    fn app(name: &str, cpu: f64, memory: f64) -> AppGroup {
        AppGroup { name: name.into(), cpu_pct: cpu, memory_bytes: (memory * GIB) as u64, ..Default::default() }
    }

    fn normal(median: f64) -> Normal {
        Normal { median, high: median * 1.5, days: 7 }
    }

    fn codes(d: &Diagnosis) -> Vec<(FindingCode, Option<&str>)> {
        d.findings.iter().map(|f| (f.code, f.app.as_deref())).collect()
    }

    #[test]
    fn a_quiet_mac_has_nothing_to_say() {
        let d = diagnose(&Context { cpu_recent: Some(12.0), ..Default::default() });
        assert!(d.findings.is_empty() && d.learning);
        assert_eq!(d.evidence.len(), 1, "only what the Mac reported");
    }

    #[test]
    fn the_worst_comes_first_and_names_who() {
        let apps = [app("Docker", 10.0, 9.0), app("Xcode", 300.0, 2.0)];
        let snapshot = Snapshot {
            memory: Some(Memory { total: 100, used: 90, pressure: MemoryPressure::Warning, ..Default::default() }),
            thermal_pressure: Some(ThermalPressure::Heavy),
            ..Default::default()
        };
        let d = diagnose(&Context { snapshot, cpu_recent: Some(95.0), apps: &apps, ..Default::default() });
        assert_eq!(
            codes(&d),
            [
                (FindingCode::Throttling, Some("Xcode")),
                (FindingCode::MemoryPressure, Some("Docker")),
                (FindingCode::CpuBusy, Some("Xcode")),
            ]
        );
        assert_eq!(d.findings[1].headline(), "Memory is short, mostly Docker.");
    }

    #[test]
    fn busy_and_unusual_depend_on_what_is_usual() {
        let apps = [app("Docker", 10.0, 9.0)];
        let mut context = Context { cpu_recent: Some(60.0), apps: &apps, ..Default::default() };
        assert!(diagnose(&context).findings.is_empty(), "60% says nothing without knowing the usual");
        context.normals.insert(Metric::CpuTotal, normal(15.0));
        context.app_normals.insert("Docker".into(), (None, Some(normal(2.0 * GIB))));
        let d = diagnose(&context);
        assert_eq!(codes(&d), [(FindingCode::CpuBusy, Some("Docker"))], "an app is named once");
        context.cpu_recent = Some(10.0);
        assert_eq!(codes(&diagnose(&context)), [(FindingCode::AppMemoryUnusual, Some("Docker"))]);
        context.app_normals.insert("Docker".into(), (None, Some(normal(8.0 * GIB))));
        assert!(diagnose(&context).findings.is_empty(), "nine is ordinary for one that usually holds eight");
    }
}
