//! The commands that explain: why the Mac is slow, what happened to it, two periods side by side and a report.

use anyhow::{Context, Result};
use macmetry_core::diagnosis::Diagnosis;
use macmetry_core::report::{Report, Section};
use macmetry_core::timeline::{Happening, HappeningKind};
use macmetry_core::units::format_bytes;
use macmetry_core::{SystemInfo, group_by_app};
use macmetry_store::{PeriodStats, Store, diagnose_now};
use macmetry_sys::sampler::{SampleOptions, Sampler};
use macmetry_sys::{reports, system};
use std::fmt::Write;
use std::time::Duration;

const DAY_MS: u64 = 86_400_000;

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The history, when there is one: without it there is nothing to compare with, which is not an error.
fn history() -> Option<Store> {
    Store::open_read_only(&macmetry_store::history_path()).ok()
}

fn diagnosis() -> Result<(SystemInfo, Diagnosis)> {
    let mut sampler = Sampler::new();
    let options = SampleOptions { processes: true, all_processes: true, ..Default::default() };
    sampler.sample(options);
    // Rates need two readings a moment apart.
    std::thread::sleep(Duration::from_secs(1));
    let snapshot = sampler.sample(options);
    let apps = group_by_app(&snapshot.processes);
    let found = diagnose_now(history().as_ref(), snapshot, &apps, system::utc_offset_ms())?;
    Ok((sampler.system().clone(), found))
}

fn render_diagnosis(found: &Diagnosis) -> String {
    let mut out = String::new();
    if found.findings.is_empty() {
        out.push_str("Nothing seems to be slowing this Mac.\n");
    }
    for (i, finding) in found.findings.iter().enumerate() {
        let _ = writeln!(out, "{}. {}\n   {}", i + 1, finding.headline(), finding.advice());
    }
    if !found.evidence.is_empty() {
        out.push_str("\nEvidence:\n");
        for evidence in &found.evidence {
            let _ = writeln!(out, "  {}", evidence.describe());
        }
    }
    if found.learning {
        out.push_str("\nNothing to compare with yet: it takes five days of history at this time of day.\n");
    }
    out
}

pub fn why(json: bool) -> Result<()> {
    let (_, found) = diagnosis()?;
    if json {
        println!("{}", serde_json::to_string_pretty(&found)?);
    } else {
        print!("{}", render_diagnosis(&found));
    }
    Ok(())
}

/// What happened since `from`: the history's part and macOS's crash reports.
fn happened(store: Option<&Store>, from: u64, to: u64) -> Result<Vec<Happening>> {
    let mut found = match store {
        Some(store) => store.timeline(from, to, system::utc_offset_ms())?,
        None => Vec::new(),
    };
    found.extend(reports::since(from).into_iter().filter(|h| h.ts_ms <= to));
    found.sort_by_key(|h| h.ts_ms);
    Ok(found)
}

fn describe(event: &Happening) -> String {
    let app = event.app.as_deref();
    let rule = event.subject.as_deref().unwrap_or("?");
    match event.kind {
        HappeningKind::Restart => "the Mac started".into(),
        HappeningKind::Sleep => format!("woke after {:.0} min of sleep", event.value.unwrap_or(0.0) / 60.0),
        HappeningKind::ThermalStart => "started slowing down because of heat".into(),
        HappeningKind::ThermalEnd => "stopped slowing down".into(),
        HappeningKind::ChargerIn => "plugged in".into(),
        HappeningKind::ChargerOut => "unplugged".into(),
        HappeningKind::AlertFired => {
            format!("alert {rule} fired{}", app.map(|a| format!(" ({a})")).unwrap_or_default())
        }
        HappeningKind::AlertResolved => format!("alert {rule} is over"),
        HappeningKind::Crash => format!("{} crashed", app.unwrap_or("a program")),
        HappeningKind::Panic => "kernel panic".into(),
        HappeningKind::Spike => format!(
            "processor reached {:.0}%{}",
            event.value.unwrap_or(0.0),
            app.map(|a| format!(", mostly {a}")).unwrap_or_default()
        ),
    }
}

/// The local date and time, without a calendar library: `MM-DD HH:MM`.
fn stamp(ts_ms: u64) -> String {
    let local = ts_ms.saturating_add_signed(system::utc_offset_ms()) / 1000;
    let (days, seconds) = (local / 86_400, local % 86_400);
    // Howard Hinnant's civil-from-days, for dates after 1970.
    let z = days + 719_468;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{month:02}-{day:02} {:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
}

pub fn events(since_ms: u64, json: bool) -> Result<()> {
    let now = now_ms();
    let found = happened(history().as_ref(), now.saturating_sub(since_ms), now)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&found)?);
    } else if found.is_empty() {
        println!("Nothing recorded in that time.");
    } else {
        for event in &found {
            println!("{}  {}", stamp(event.ts_ms), describe(event));
        }
    }
    Ok(())
}

/// The last `days` days and the `days` before them.
fn periods(store: &Store, days: u32) -> Result<[PeriodStats; 2]> {
    let span = u64::from(days) * DAY_MS;
    let now = now_ms();
    let found = reports::since(now.saturating_sub(2 * span));
    let side = |from: u64| -> Result<PeriodStats> {
        let mut stats = store.period_stats(from, from + span)?;
        stats.count_reports(&found);
        Ok(stats)
    };
    Ok([side(now.saturating_sub(2 * span))?, side(now.saturating_sub(span))?])
}

type Row = (&'static str, fn(&PeriodStats) -> Option<String>);

/// Each measure and how a period reads in it; `None` when nothing was recorded.
const ROWS: [Row; 6] = [
    ("Average CPU", |s| s.cpu_pct.map(|v| format!("{v:.0}%"))),
    ("Average memory", |s| s.memory_pct.map(|v| format!("{v:.0}%"))),
    ("Average power", |s| s.power_w.map(|v| format!("{v:.1} W"))),
    ("Battery, screen on", |s| s.drain_pct_per_hour.map(|v| format!("{v:.1} %/h"))),
    ("Crashes", |s| (s.minutes > 0).then(|| s.crashes.to_string())),
    ("Kernel panics", |s| (s.minutes > 0).then(|| s.panics.to_string())),
];

pub fn compare(days: u32, json: bool) -> Result<()> {
    let store = history().context("There is no history yet. Run the app or `macmetry record`.")?;
    let sides = periods(&store, days)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&sides)?);
        return Ok(());
    }
    if sides.iter().all(|s| s.minutes == 0) {
        println!("Nothing has been recorded in those days yet.");
        return Ok(());
    }
    println!("{:<20} {:>12} {:>12}", "", format!("{days} d before"), format!("last {days} d"));
    for (name, read) in ROWS {
        let [before, after] = [read(&sides[0]), read(&sides[1])];
        if before.is_some() || after.is_some() {
            let dash = || "-".to_string();
            println!("{name:<20} {:>12} {:>12}", before.unwrap_or_else(dash), after.unwrap_or_else(dash));
        }
    }
    Ok(())
}

/// The report as a page. No serial numbers, paths or addresses: it is meant to be handed to someone.
pub fn report_html() -> Result<String> {
    let (info, found) = diagnosis()?;
    let section =
        |title: &str, rows: Vec<(String, String)>, notes: Vec<String>| Section { title: title.into(), rows, notes };
    let row = |name: &str, value: String| (name.to_string(), value);
    let mut sections = vec![section(
        "This Mac",
        vec![
            row("Model", info.model),
            row("Chip", info.chip),
            row("macOS", info.os_version),
            row("Memory", format_bytes(info.memory_bytes)),
        ],
        Vec::new(),
    )];
    let mut notes: Vec<String> = found.findings.iter().map(|f| f.headline()).collect();
    if notes.is_empty() {
        notes.push("Nothing seems to be slowing this Mac.".into());
    }
    let now = found
        .evidence
        .iter()
        .map(|e| row(e.metric.label(), macmetry_core::alerts::format_value(e.metric, e.now)))
        .collect();
    sections.push(section("Now", now, notes));
    let store = history();
    if let Some(store) = &store {
        let [_, week] = periods(store, 7)?;
        if week.minutes > 0 {
            let rows = ROWS.iter().filter_map(|(name, read)| Some(row(name, read(&week)?))).collect();
            sections.push(section("Last 7 days", rows, Vec::new()));
        }
    }
    let drives: Vec<(String, String)> = macmetry_sys::smart::health()
        .unwrap_or_default()
        .iter()
        .map(|d| {
            let used = d.percentage_used.map(|v| format!(", {v}% of rated wear used")).unwrap_or_default();
            (d.model.clone(), format!("{:?}{used}", d.grade))
        })
        .collect();
    if !drives.is_empty() {
        sections.push(section("Drives", drives, Vec::new()));
    }
    Report { lang: "en".into(), title: "Health report".into(), subtitle: "Made by macmetry".into(), sections }
        .to_html()
        .map_err(anyhow::Error::msg)
}
