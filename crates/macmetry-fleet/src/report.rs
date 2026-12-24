//! What a paired Mac is told: a few totals about this one. There is no field for an app, a process, a path, an
//! address or a serial number.

use serde::{Deserialize, Serialize};

const MAX_NAME: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriveState {
    Good,
    Attention,
    Replace,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Report {
    pub name: String,
    pub chip: String,
    pub macos: String,
    pub cpu_pct: Option<f64>,
    pub memory_pct: Option<f64>,
    pub disk_used_pct: Option<f64>,
    pub temperature_c: Option<f64>,
    pub energy_today_kwh: Option<f64>,
    pub drive: Option<DriveState>,
    pub alerts: u32,
}

/// The reports of several Macs as CSV, one row each. A number a Mac does not have is an empty cell.
pub fn reports_csv(reports: &[Report]) -> String {
    let mut out =
        String::from("name,chip,macos,cpu_pct,memory_pct,disk_used_pct,temperature_c,energy_today_kwh,drive,alerts\n");
    // A name starting like a formula would run as one when the file is opened in a spreadsheet.
    let text = |v: &str| {
        let safe = if v.starts_with(['=', '+', '-', '@']) { format!("'{v}") } else { v.to_string() };
        format!("\"{}\"", safe.replace('"', "\"\""))
    };
    let number = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v:.3}"));
    for r in reports {
        let drive = match r.drive {
            Some(DriveState::Good) => "good",
            Some(DriveState::Attention) => "attention",
            Some(DriveState::Replace) => "replace",
            None => "",
        };
        out.push_str(
            &[
                text(&r.name),
                text(&r.chip),
                text(&r.macos),
                number(r.cpu_pct),
                number(r.memory_pct),
                number(r.disk_used_pct),
                number(r.temperature_c),
                number(r.energy_today_kwh),
                drive.to_string(),
                r.alerts.to_string(),
            ]
            .join(","),
        );
        out.push('\n');
    }
    out
}

/// Text from another Mac, or a name a person typed: nothing that could disguise it, and not too long.
pub fn clean_name(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    let kept: String = text.chars().filter(|c| !hidden(*c)).collect();
    let short: String = kept.trim().chars().take(MAX_NAME).collect();
    if short.is_empty() { "Mac".to_string() } else { short }
}

impl Report {
    /// What can be shown: text cleaned and numbers that are not possible left out.
    pub fn sanitized(self) -> Self {
        let within = |v: Option<f64>, low: f64, high: f64| v.filter(|v| v.is_finite() && (low..=high).contains(v));
        Self {
            name: clean_name(&self.name),
            chip: clean_name(&self.chip),
            macos: clean_name(&self.macos),
            cpu_pct: within(self.cpu_pct, 0.0, 100.0),
            memory_pct: within(self.memory_pct, 0.0, 100.0),
            disk_used_pct: within(self.disk_used_pct, 0.0, 100.0),
            temperature_c: within(self.temperature_c, -50.0, 200.0),
            energy_today_kwh: within(self.energy_today_kwh, 0.0, 10_000.0),
            drive: self.drive,
            alerts: self.alerts.min(1_000),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_disguise_itself_or_run_on() {
        assert_eq!(clean_name("  Mac\u{202e}mini\n\u{200b} "), "Macmini");
        assert_eq!(clean_name("\u{0007}"), "Mac");
        assert_eq!(clean_name(&"x".repeat(500)).chars().count(), MAX_NAME);
    }

    #[test]
    fn the_csv_leaves_gaps_empty_and_runs_no_formula() {
        let odd = Report { name: "=cmd()".into(), chip: "a \"b\", c".into(), cpu_pct: Some(1.0), ..Default::default() };
        let csv = reports_csv(&[odd]);
        assert_eq!(csv.lines().nth(1), Some("\"'=cmd()\",\"a \"\"b\"\", c\",\"\",1.000,,,,,,0"));
    }

    #[test]
    fn impossible_numbers_are_left_out() {
        let report = Report {
            cpu_pct: Some(101.0),
            memory_pct: Some(f64::NAN),
            disk_used_pct: Some(50.0),
            temperature_c: Some(1e9),
            alerts: u32::MAX,
            ..Default::default()
        }
        .sanitized();
        assert_eq!((report.cpu_pct, report.memory_pct, report.temperature_c), (None, None, None));
        assert_eq!((report.disk_used_pct, report.alerts), (Some(50.0), 1_000));
    }
}
