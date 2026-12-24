//! The battery's health over the years: one row per day with the last reading of it.

use crate::{DAY_MS, ENERGY_RETENTION_MS, Result, Store};
use macmetry_core::{Battery, BatteryMinute, Drain, Metric, Sleep, drain};
use rusqlite::params;
use serde::{Deserialize, Serialize};

/// The drain is worked out from the last week, so it says how the Mac behaves now.
const DRAIN_RANGE_MS: u64 = 7 * DAY_MS;
/// Stretches of sleep are kept as long as the power minutes.
pub(crate) const SLEEP_RETENTION_MS: u64 = ENERGY_RETENTION_MS;
/// How long daily battery rows are kept.
pub const BATTERY_RETENTION_DAYS: u32 = 5 * 365;

pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS battery_days (
    day INTEGER PRIMARY KEY,
    health REAL, capacity INTEGER, cycles INTEGER
);
CREATE TABLE IF NOT EXISTS sleeps (
    start INTEGER PRIMARY KEY, end INTEGER NOT NULL, asleep INTEGER NOT NULL,
    percent_before REAL, percent_after REAL, ac_before INTEGER NOT NULL, ac_after INTEGER NOT NULL
);";

/// The battery on one day, counted from the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BatteryDay {
    pub day: u32,
    pub health_pct: Option<f64>,
    pub capacity_mah: Option<u32>,
    pub cycles: Option<u32>,
}

impl Store {
    /// Keeps today's row. A later reading of the same day replaces the earlier one, and a reading that says nothing
    /// about the battery's wear is not kept.
    pub fn record_battery(&self, now_ms: u64, battery: &Battery) -> Result<()> {
        let day = (now_ms / DAY_MS) as u32;
        if battery.health_pct.is_some() || battery.capacity_mah.is_some() || battery.cycle_count.is_some() {
            self.conn.execute(
                "INSERT OR REPLACE INTO battery_days (day, health, capacity, cycles) VALUES (?1, ?2, ?3, ?4)",
                params![day, battery.health_pct, battery.capacity_mah, battery.cycle_count],
            )?;
        }
        self.conn.execute("DELETE FROM battery_days WHERE day < ?1", [day.saturating_sub(BATTERY_RETENTION_DAYS)])?;
        Ok(())
    }

    /// The recorded days, oldest first. A history made before this existed has none.
    pub fn battery_history(&self) -> Result<Vec<BatteryDay>> {
        if !self.has_table("battery_days")? {
            return Ok(Vec::new());
        }
        let mut statement = self.conn.prepare("SELECT day, health, capacity, cycles FROM battery_days ORDER BY day")?;
        let rows = statement.query_map([], |row| {
            Ok(BatteryDay { day: row.get(0)?, health_pct: row.get(1)?, capacity_mah: row.get(2)?, cycles: row.get(3)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

impl Store {
    pub(crate) fn record_sleep(&self, sleep: &Sleep) -> Result<()> {
        let int = |v: u64| i64::try_from(v).unwrap_or(i64::MAX);
        self.conn.execute(
            "INSERT OR REPLACE INTO sleeps (start, end, asleep, percent_before, percent_after, ac_before, ac_after)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                int(sleep.start_ms),
                int(sleep.end_ms),
                int(sleep.asleep_ms),
                sleep.percent_before,
                sleep.percent_after,
                sleep.on_ac_before,
                sleep.on_ac_after
            ],
        )?;
        Ok(())
    }

    /// The stretches of sleep that ended after `from_ms`, oldest first.
    pub fn sleeps(&self, from_ms: u64) -> Result<Vec<Sleep>> {
        if !self.has_table("sleeps")? {
            return Ok(Vec::new());
        }
        let mut statement = self.conn.prepare(
            "SELECT start, end, asleep, percent_before, percent_after, ac_before, ac_after FROM sleeps
             WHERE end >= ?1 ORDER BY start",
        )?;
        let rows = statement.query_map([i64::try_from(from_ms).unwrap_or(i64::MAX)], |row| {
            let time = |i| row.get::<_, i64>(i).map(|v| v.max(0) as u64);
            Ok(Sleep {
                start_ms: time(0)?,
                end_ms: time(1)?,
                asleep_ms: time(2)?,
                percent_before: row.get(3)?,
                percent_after: row.get(4)?,
                on_ac_before: row.get(5)?,
                on_ac_after: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// How fast the battery has been going down over the last week.
    pub fn battery_drain(&self, now_ms: u64) -> Result<Drain> {
        self.drain_between(now_ms.saturating_sub(DRAIN_RANGE_MS), i64::MAX as u64)
    }

    pub(crate) fn drain_between(&self, from: u64, to: u64) -> Result<Drain> {
        let mut statement = self.conn.prepare(
            "SELECT p.ts, p.avg, a.avg, s.avg FROM minutes p
             JOIN minutes a ON a.ts = p.ts AND a.metric = ?2
             LEFT JOIN minutes s ON s.ts = p.ts AND s.metric = ?3
             WHERE p.metric = ?1 AND p.ts >= ?4 AND p.ts < ?5 ORDER BY p.ts",
        )?;
        let rows = statement.query_map(
            params![
                Metric::BatteryPercent.key(),
                Metric::PowerOnAc.key(),
                Metric::DisplayOn.key(),
                i64::try_from(from).unwrap_or(i64::MAX),
                i64::try_from(to).unwrap_or(i64::MAX)
            ],
            |row| {
                Ok(BatteryMinute {
                    ts_ms: row.get::<_, i64>(0)?.max(0) as u64,
                    percent: row.get(1)?,
                    on_ac: row.get(2)?,
                    screen_on: row.get(3)?,
                })
            },
        )?;
        let minutes: Vec<BatteryMinute> = rows.collect::<std::result::Result<_, _>>()?;
        let mut sleeps = self.sleeps(from)?;
        sleeps.retain(|s| s.end_ms < to);
        Ok(drain(&minutes, &sleeps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        (dir, store)
    }

    fn battery(health: f64, cycles: u32) -> Battery {
        Battery { health_pct: Some(health), capacity_mah: Some(6000), cycle_count: Some(cycles), ..Default::default() }
    }

    #[test]
    fn one_row_per_day_with_the_latest_reading() {
        let (_dir, store) = open();
        store.record_battery(DAY_MS * 100, &battery(92.0, 10)).unwrap();
        store.record_battery(DAY_MS * 100 + 5, &battery(91.5, 11)).unwrap();
        store.record_battery(DAY_MS * 101, &battery(91.0, 12)).unwrap();
        let days = store.battery_history().unwrap();
        assert_eq!(
            days.iter().map(|d| (d.day, d.health_pct, d.cycles)).collect::<Vec<_>>(),
            [(100, Some(91.5), Some(11)), (101, Some(91.0), Some(12))]
        );
    }

    #[test]
    fn old_days_go_and_a_reading_without_wear_is_not_a_day() {
        let (_dir, store) = open();
        store.record_battery(DAY_MS * 10, &battery(99.0, 1)).unwrap();
        store.record_battery(DAY_MS * u64::from(11 + BATTERY_RETENTION_DAYS), &Battery::default()).unwrap();
        assert!(store.battery_history().unwrap().is_empty());
    }

    #[test]
    fn a_history_from_before_has_no_battery_days_and_clearing_empties_them() {
        let (dir, store) = open();
        store.record_battery(DAY_MS, &battery(99.0, 1)).unwrap();
        store.clear().unwrap();
        assert!(store.battery_history().unwrap().is_empty());
        store.conn.execute("DROP TABLE battery_days", []).unwrap();
        drop(store);
        let old = Store::open_read_only(&dir.path().join("h.sqlite")).unwrap();
        assert!(old.battery_history().unwrap().is_empty());
    }
}

#[cfg(test)]
mod drain_tests {
    use super::*;
    use macmetry_core::{ChargeState, Snapshot};

    fn snapshot(ts: u64, percent: f64, sleep: Option<Sleep>) -> Snapshot {
        Snapshot {
            timestamp_ms: ts,
            battery: Some(Battery { percent, state: ChargeState::Discharging, ..Default::default() }),
            display_on: Some(true),
            sleep,
            ..Default::default()
        }
    }

    #[test]
    fn what_is_recorded_gives_the_drain() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        let t0 = DAY_MS * 100;
        for n in 0..=40u64 {
            store.record(&snapshot(t0 + n * 60_000, 90.0 - n as f64 / 2.0, None)).unwrap();
        }
        let night = Sleep {
            start_ms: t0 + 2_400_000,
            end_ms: t0 + 9_600_000,
            asleep_ms: 7_200_000,
            percent_before: Some(70.0),
            percent_after: Some(68.0),
            ..Default::default()
        };
        store.record(&snapshot(t0 + 9_600_000, 68.0, Some(night))).unwrap();
        store.maintain(t0 + 9_700_000).unwrap();
        let drain = store.battery_drain(t0 + 9_700_000).unwrap();
        assert!((drain.screen_on_pct_per_hour.unwrap() - 30.0).abs() < 1e-9);
        assert_eq!(drain.asleep_pct_per_hour, Some(1.0));
        assert_eq!(store.sleeps(0).unwrap(), [night]);
        store.clear().unwrap();
        assert!(store.sleeps(0).unwrap().is_empty());
    }
}
