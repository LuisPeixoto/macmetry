//! When something that has been going one way would reach a limit. Only said when the days recorded line up well
//! enough: a guess from noise is worse than no answer.

use serde::{Deserialize, Serialize};

/// Free space is judged from a week; a battery wears too slowly to say anything in less than a month.
const DISK_MIN_DAYS: u32 = 7;
const BATTERY_MIN_DAYS: u32 = 30;
/// Share of the ups and downs a straight line has to explain (r²).
const DISK_FIT: f64 = 0.7;
const BATTERY_FIT: f64 = 0.5;
/// Further out than this is not worth saying.
const DISK_HORIZON_DAYS: f64 = 365.0;
const BATTERY_HORIZON_DAYS: f64 = 5.0 * 365.0;
/// The health a battery is usually rated to keep.
const BATTERY_LIMIT_PCT: f64 = 80.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForecastKind {
    DiskFull,
    BatteryWorn,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Forecast {
    pub kind: ForecastKind,
    /// Days from the last one recorded.
    pub days: f64,
    /// How many days of history it was worked out from.
    pub from_days: u32,
}

/// Days until a falling series of `(day, value)`, one per day and in order, reaches `limit`.
fn days_until(points: &[(u32, f64)], limit: f64, min_days: u32, fit: f64, horizon: f64) -> Option<(f64, u32)> {
    let (first, last) = (*points.first()?, *points.last()?);
    if (points.len() as u32) < min_days || last.1 <= limit {
        return None;
    }
    let n = points.len() as f64;
    let mean_x = points.iter().map(|p| f64::from(p.0)).sum::<f64>() / n;
    let mean_y = points.iter().map(|p| p.1).sum::<f64>() / n;
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for &(x, y) in points {
        let (dx, dy) = (f64::from(x) - mean_x, y - mean_y);
        (sxy, sxx, syy) = (sxy + dx * dy, sxx + dx * dx, syy + dy * dy);
    }
    let slope = sxy / sxx;
    let explained = sxy * sxy / (sxx * syy);
    // A change of under one point over the whole stretch is the reading's own wobble.
    let fell = -slope * f64::from(last.0.saturating_sub(first.0));
    if !(slope < 0.0 && explained >= fit && fell >= 1.0) {
        return None;
    }
    let days = (last.1 - limit) / -slope;
    (days <= horizon).then_some((days, points.len() as u32))
}

/// From each day's average free share of the startup disk, in percent.
pub fn disk_full(free_pct: &[(u32, f64)]) -> Option<Forecast> {
    let (days, from_days) = days_until(free_pct, 0.0, DISK_MIN_DAYS, DISK_FIT, DISK_HORIZON_DAYS)?;
    Some(Forecast { kind: ForecastKind::DiskFull, days, from_days })
}

/// From each day's battery health, in percent.
pub fn battery_worn(health_pct: &[(u32, f64)]) -> Option<Forecast> {
    let (days, from_days) =
        days_until(health_pct, BATTERY_LIMIT_PCT, BATTERY_MIN_DAYS, BATTERY_FIT, BATTERY_HORIZON_DAYS)?;
    Some(Forecast { kind: ForecastKind::BatteryWorn, days, from_days })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(days: u32, value: impl Fn(u32) -> f64) -> Vec<(u32, f64)> {
        (0..days).map(|d| (20_000 + d, value(d))).collect()
    }

    #[test]
    fn a_steady_fall_says_when() {
        let found = disk_full(&series(10, |d| 50.0 - f64::from(d))).unwrap();
        assert!((found.days - 41.0).abs() < 1e-9, "{found:?}");
        let found = battery_worn(&series(40, |d| 95.0 - f64::from(d) * 0.1)).unwrap();
        assert!((found.days - 111.0).abs() < 1e-6, "{found:?}");
    }

    #[test]
    fn says_nothing_without_a_clear_trend() {
        assert_eq!(disk_full(&series(6, |d| 50.0 - f64::from(d))), None, "too few days");
        assert_eq!(disk_full(&series(20, |_| 50.0)), None, "flat");
        assert_eq!(disk_full(&series(20, |d| 50.0 + f64::from(d))), None, "getting emptier");
        assert_eq!(disk_full(&series(20, |d| if d % 2 == 0 { 70.0 } else { 20.0 })), None, "noise");
        assert_eq!(disk_full(&series(20, |d| 90.0 - f64::from(d) * 0.06)), None, "too far off to say");
        assert_eq!(battery_worn(&series(29, |d| 95.0 - f64::from(d) * 0.2)), None, "a battery needs a month");
        assert_eq!(battery_worn(&series(40, |d| 81.0 - f64::from(d) * 0.1)), None, "already under");
        assert_eq!(disk_full(&[]), None);
    }
}
