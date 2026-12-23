//! The health of a physical drive, and the verdict on it. Pure: the collectors fill the numbers in.
//!
//! A number a drive does not report is `None`, never zero. What a SATA maker-specific attribute means is not guessed.

use serde::{Deserialize, Serialize};

/// Wear at which a drive deserves planning, in percent of its rated life.
pub const WEAR_ATTENTION_PCT: u8 = 80;
/// How close the spare may get to the maker's threshold before it is worth saying.
pub const SPARE_MARGIN_PCT: u8 = 10;
/// From this temperature a drive is hot.
pub const HOT_C: f64 = 70.0;

/// What could be read from the drive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", content = "message", rename_all = "snake_case")]
pub enum HealthStatus {
    Read,
    /// macOS offers no health data for this drive, as for most USB enclosures.
    #[default]
    Unsupported,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    Good,
    Attention,
    Replace,
    /// Nothing was read.
    #[default]
    Unknown,
}

/// Why a drive got its grade. The keys are stable; each interface writes its own sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    DriveSaysFailing,
    SpareBelowThreshold,
    ReadOnly,
    ReliabilityDegraded,
    AttributeBelowThreshold,
    WornOut,
    WearHigh,
    SpareLow,
    MediaErrors,
    ReallocatedSectors,
    PendingSectors,
    Hot,
}

impl Reason {
    /// What it means, in English. The app writes its own, translated.
    pub fn sentence(self) -> &'static str {
        use Reason::*;
        match self {
            DriveSaysFailing => "the drive says it is failing",
            SpareBelowThreshold => "the spare space is below the maker's threshold",
            ReadOnly => "the drive has turned read-only",
            ReliabilityDegraded => "the drive reports degraded reliability",
            AttributeBelowThreshold => "an attribute that predicts failure reached its threshold",
            WornOut => "it has used all of its rated life",
            WearHigh => "it has used most of its rated life",
            SpareLow => "the spare space is getting low",
            MediaErrors => "it has had errors reading or writing its cells",
            ReallocatedSectors => "it has moved bad sectors to spare ones",
            PendingSectors => "some sectors cannot be read and wait to be moved",
            Hot => "it is hot",
        }
    }

    fn grade(self) -> Grade {
        use Reason::*;
        match self {
            DriveSaysFailing | SpareBelowThreshold | ReadOnly | ReliabilityDegraded | AttributeBelowThreshold => {
                Grade::Replace
            }
            WornOut | WearHigh | SpareLow | MediaErrors | ReallocatedSectors | PendingSectors | Hot => Grade::Attention,
        }
    }
}

/// One line of the raw table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct HealthAttribute {
    /// The ATA number; NVMe fields have none.
    pub id: Option<u8>,
    /// A stable name such as `reallocated`, or `unknown`.
    pub key: String,
    pub current: Option<u8>,
    pub worst: Option<u8>,
    pub threshold: Option<u8>,
    pub raw: String,
}

/// The health of one physical drive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DriveHealth {
    /// Recognises the same drive again without saying its serial number.
    pub id: String,
    /// For example `disk0`.
    pub bsd_name: String,
    pub model: String,
    pub firmware: String,
    pub link: String,
    pub internal: bool,
    pub solid_state: Option<bool>,
    pub size: u64,
    /// Names of the mounted volumes on this drive.
    pub volumes: Vec<String>,
    pub status: HealthStatus,
    pub percentage_used: Option<u8>,
    pub spare_pct: Option<u8>,
    pub spare_threshold_pct: Option<u8>,
    pub temperature_c: Option<f64>,
    pub written_bytes: Option<u64>,
    pub read_bytes: Option<u64>,
    pub power_on_hours: Option<u64>,
    pub power_cycles: Option<u64>,
    pub unsafe_shutdowns: Option<u64>,
    pub media_errors: Option<u64>,
    pub reallocated_sectors: Option<u64>,
    pub pending_sectors: Option<u64>,
    pub attributes: Vec<HealthAttribute>,
    pub grade: Grade,
    pub reasons: Vec<Reason>,
}

/// Flags of the drive that do not show in a number.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    /// The drive's own verdict.
    pub failing: bool,
    pub read_only: bool,
    pub degraded: bool,
    /// A pre-failure ATA attribute is at or under its threshold.
    pub attribute_crossed: bool,
}

impl DriveHealth {
    /// Sets `grade` and `reasons` from the numbers and the flags.
    pub fn judge(&mut self, flags: Flags) {
        let mut reasons = Vec::new();
        let mut add = |when: bool, reason| {
            if when {
                reasons.push(reason);
            }
        };
        let spare = self.spare_pct.zip(self.spare_threshold_pct);
        add(flags.failing, Reason::DriveSaysFailing);
        add(spare.is_some_and(|(s, t)| s < t), Reason::SpareBelowThreshold);
        add(flags.read_only, Reason::ReadOnly);
        add(flags.degraded, Reason::ReliabilityDegraded);
        add(flags.attribute_crossed, Reason::AttributeBelowThreshold);
        add(self.percentage_used.is_some_and(|u| u >= 100), Reason::WornOut);
        add(self.percentage_used.is_some_and(|u| (WEAR_ATTENTION_PCT..100).contains(&u)), Reason::WearHigh);
        add(spare.is_some_and(|(s, t)| s >= t && s < t.saturating_add(SPARE_MARGIN_PCT)), Reason::SpareLow);
        add(self.media_errors.is_some_and(|n| n > 0), Reason::MediaErrors);
        add(self.reallocated_sectors.is_some_and(|n| n > 0), Reason::ReallocatedSectors);
        add(self.pending_sectors.is_some_and(|n| n > 0), Reason::PendingSectors);
        add(self.temperature_c.is_some_and(|c| c >= HOT_C), Reason::Hot);
        self.grade = match self.status {
            HealthStatus::Read => reasons.iter().map(|r| r.grade()).max_by_key(|g| *g as u8).unwrap_or(Grade::Good),
            _ => Grade::Unknown,
        };
        self.reasons = reasons;
    }
}

/// A stable identity for a drive from what tells it apart. FNV-1a, so it does not depend on the Rust version.
pub fn drive_id(model: &str, serial: &str, size: u64) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in model.bytes().chain([0]).chain(serial.bytes()).chain([0]).chain(size.to_le_bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// The numbers of all drives that the history charts and the alerts use.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct DriveSummary {
    /// Drives graded [`Grade::Replace`].
    pub failing: u32,
    pub worst_used_pct: Option<u8>,
    pub lowest_spare_pct: Option<u8>,
    pub hottest_c: Option<f64>,
}

/// `None` when no drive could be read, so nothing is shown as zero.
pub fn summarize(drives: &[DriveHealth]) -> Option<DriveSummary> {
    let read: Vec<&DriveHealth> = drives.iter().filter(|d| d.status == HealthStatus::Read).collect();
    if read.is_empty() {
        return None;
    }
    Some(DriveSummary {
        failing: read.iter().filter(|d| d.grade == Grade::Replace).count() as u32,
        worst_used_pct: read.iter().filter_map(|d| d.percentage_used).max(),
        lowest_spare_pct: read.iter().filter_map(|d| d.spare_pct).min(),
        hottest_c: read.iter().filter_map(|d| d.temperature_c).max_by(f64::total_cmp),
    })
}

/// One day of one drive's history.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct DriveDay {
    /// Days since the Unix epoch.
    pub day: u32,
    pub written_bytes: Option<u64>,
    pub percentage_used: Option<u8>,
    pub spare_pct: Option<u8>,
    pub media_errors: Option<u64>,
}

/// Days of history needed before a lifetime is estimated.
pub const ESTIMATE_DAYS: u32 = 14;
/// Only the last days count, so an old habit does not decide the estimate.
const ESTIMATE_WINDOW_DAYS: u32 = 30;

/// An estimate of the life left at the recent rate of writing. Rough: drives report wear in whole percent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lifetime {
    pub bytes_per_day: f64,
    /// `None` when nothing was written or wear is still 0, so there is nothing to extrapolate from.
    pub days_left: Option<f64>,
}

/// `history` must be in day order. `None` until it spans [`ESTIMATE_DAYS`].
pub fn lifetime(history: &[DriveDay]) -> Option<Lifetime> {
    let last = history.last()?;
    let first_day = history.first()?.day;
    if last.day.saturating_sub(first_day) < ESTIMATE_DAYS - 1 {
        return None;
    }
    let from = last.day.saturating_sub(ESTIMATE_WINDOW_DAYS);
    let start = history.iter().find(|d| d.day >= from && d.written_bytes.is_some())?;
    let (now, then) = (last.written_bytes?, start.written_bytes?);
    let span = last.day.saturating_sub(start.day);
    if span == 0 {
        return None;
    }
    let bytes_per_day = now.saturating_sub(then) as f64 / f64::from(span);
    let days_left = last
        .percentage_used
        .filter(|&u| u > 0 && u < 100 && bytes_per_day > 0.0)
        .map(|used| now as f64 * f64::from(100 - used) / f64::from(used) / bytes_per_day);
    Some(Lifetime { bytes_per_day, days_left })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read() -> DriveHealth {
        DriveHealth {
            status: HealthStatus::Read,
            percentage_used: Some(7),
            spare_pct: Some(100),
            spare_threshold_pct: Some(10),
            media_errors: Some(0),
            ..Default::default()
        }
    }

    fn judged(change: impl FnOnce(&mut DriveHealth), flags: Flags) -> (Grade, Vec<Reason>) {
        let mut d = read();
        change(&mut d);
        d.judge(flags);
        (d.grade, d.reasons)
    }

    #[test]
    fn a_healthy_drive_is_good_with_no_reason() {
        assert_eq!(judged(|_| {}, Flags::default()), (Grade::Good, vec![]));
    }

    #[test]
    fn every_boundary_of_the_verdict() {
        let none = Flags::default();
        assert_eq!(judged(|d| d.percentage_used = Some(79), none).0, Grade::Good);
        assert_eq!(judged(|d| d.percentage_used = Some(80), none).1, [Reason::WearHigh]);
        assert_eq!(judged(|d| d.percentage_used = Some(100), none).1, [Reason::WornOut]);
        assert_eq!(judged(|d| d.spare_pct = Some(20), none).0, Grade::Good);
        assert_eq!(judged(|d| d.spare_pct = Some(19), none).1, [Reason::SpareLow]);
        assert_eq!(judged(|d| d.spare_pct = Some(10), none).0, Grade::Attention);
        assert_eq!(judged(|d| d.spare_pct = Some(9), none), (Grade::Replace, vec![Reason::SpareBelowThreshold]));
        assert_eq!(judged(|d| d.media_errors = Some(1), none).0, Grade::Attention);
        assert_eq!(judged(|d| d.temperature_c = Some(69.9), none).0, Grade::Good);
        assert_eq!(judged(|d| d.temperature_c = Some(70.0), none).1, [Reason::Hot]);
        assert_eq!(judged(|d| d.pending_sectors = Some(2), none).1, [Reason::PendingSectors]);
    }

    #[test]
    fn the_worst_reason_decides() {
        let (grade, reasons) = judged(|d| d.percentage_used = Some(90), Flags { failing: true, ..Default::default() });
        assert_eq!(grade, Grade::Replace);
        assert_eq!(reasons, [Reason::DriveSaysFailing, Reason::WearHigh]);
    }

    #[test]
    fn a_drive_that_was_not_read_has_no_grade() {
        let mut d = DriveHealth::default();
        d.judge(Flags::default());
        assert_eq!(d.grade, Grade::Unknown);
        assert_eq!(summarize(&[d]), None);
    }

    #[test]
    fn the_summary_takes_the_worst_of_each_number() {
        let mut a = read();
        a.temperature_c = Some(40.0);
        let mut b = read();
        (b.percentage_used, b.spare_pct, b.temperature_c) = (Some(86), Some(5), Some(61.0));
        for d in [&mut a, &mut b] {
            d.judge(Flags::default());
        }
        let s = summarize(&[a, b]).unwrap();
        assert_eq!((s.failing, s.worst_used_pct, s.lowest_spare_pct, s.hottest_c), (1, Some(86), Some(5), Some(61.0)));
    }

    #[test]
    fn the_identity_is_stable_and_tells_drives_apart() {
        let a = drive_id("SSD", "A1", 10);
        assert_eq!(a, drive_id("SSD", "A1", 10));
        assert_ne!(a, drive_id("SSD", "A2", 10));
        assert!(!a.contains("A1"));
        assert_eq!(a.len(), 16);
    }

    fn day(day: u32, written: u64, used: u8) -> DriveDay {
        DriveDay { day, written_bytes: Some(written), percentage_used: Some(used), ..Default::default() }
    }

    #[test]
    fn a_lifetime_needs_two_weeks() {
        assert!(lifetime(&[]).is_none());
        assert!(lifetime(&[day(1, 0, 10), day(13, 100, 10)]).is_none());
        let found = lifetime(&[day(1, 9_000, 10), day(14, 10_300, 10)]).unwrap();
        assert_eq!(found.bytes_per_day, 100.0);
        // 10% used by 10300 bytes leaves 92700 bytes, at 100 a day.
        assert_eq!(found.days_left, Some(927.0));
    }

    #[test]
    fn no_wear_or_no_writing_gives_no_days_left() {
        assert_eq!(lifetime(&[day(1, 10, 0), day(20, 30, 0)]).unwrap().days_left, None);
        assert_eq!(lifetime(&[day(1, 10, 5), day(20, 10, 5)]).unwrap().days_left, None);
    }
}
