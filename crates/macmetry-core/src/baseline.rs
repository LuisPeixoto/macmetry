//! What this Mac usually shows at an hour of the day, so a reading can be told apart from an ordinary one.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const HOUR_MS: u64 = 3_600_000;
const DAY_MS: u64 = 24 * HOUR_MS;

/// Fewer days than this at an hour say nothing about what is usual.
pub const ENOUGH_DAYS: usize = 5;

/// The usual values at one hour of the day.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Normal {
    pub median: f64,
    /// Nine readings in ten are at or under this.
    pub high: f64,
    /// How many different days it was worked out from.
    pub days: u32,
}

/// The hour of the day and the day, where the person is.
fn clock(ts_ms: u64, offset_ms: i64) -> (u64, u64) {
    let local = ts_ms.saturating_add_signed(offset_ms);
    (local % DAY_MS / HOUR_MS, local / DAY_MS)
}

/// What is usual at the hour of `ts_ms`, from `(timestamp_ms, value)` readings of other days. The day of `ts_ms` is
/// left out, so what is happening now does not become its own normal. `None` until [`ENOUGH_DAYS`] days have that hour.
pub fn normal_at(points: &[(u64, f64)], ts_ms: u64, offset_ms: i64) -> Option<Normal> {
    let (hour, today) = clock(ts_ms, offset_ms);
    let mut days = BTreeSet::new();
    let mut values = Vec::new();
    for &(at, value) in points {
        let (h, day) = clock(at, offset_ms);
        if h == hour && day != today && value.is_finite() {
            days.insert(day);
            values.push(value);
        }
    }
    if days.len() < ENOUGH_DAYS {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let at = |share: f64| values[((values.len() - 1) as f64 * share).round() as usize];
    Some(Normal { median: at(0.5), high: at(0.9), days: days.len() as u32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten readings at 15:00 on each of `days` days.
    fn afternoons(days: u64, value: impl Fn(u64) -> f64) -> Vec<(u64, f64)> {
        (0..days)
            .flat_map(|d| (0..10).map(move |m| (d * DAY_MS + 15 * HOUR_MS + m * 60_000, d)))
            .map(|(t, d)| (t, value(d)))
            .collect()
    }

    #[test]
    fn the_usual_is_the_middle_of_the_other_days_at_that_hour() {
        let points = afternoons(7, |d| d as f64 * 10.0);
        let now = 6 * DAY_MS + 15 * HOUR_MS;
        let normal = normal_at(&points, now, 0).unwrap();
        assert_eq!((normal.days, normal.high), (6, 50.0), "today is left out");
        assert_eq!(normal.median, 30.0);
        assert_eq!(normal_at(&points, now + HOUR_MS, 0), None, "nothing was recorded at 16:00");
    }

    #[test]
    fn too_few_days_say_nothing() {
        let points = afternoons(5, |_| 1.0);
        assert!(normal_at(&points, 20 * DAY_MS + 15 * HOUR_MS, 0).is_some());
        assert_eq!(normal_at(&points, 4 * DAY_MS + 15 * HOUR_MS, 0), None, "only four other days");
    }

    #[test]
    fn the_hour_is_the_persons_own() {
        let points = afternoons(6, |_| 1.0);
        // 15:00 UTC is 12:00 three hours west.
        let west = -3 * HOUR_MS as i64;
        assert!(normal_at(&points, 30 * DAY_MS + 15 * HOUR_MS, west).is_some());
        assert_eq!(normal_at(&points, 30 * DAY_MS + 12 * HOUR_MS, west), None);
    }
}
