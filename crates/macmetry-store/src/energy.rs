//! Energy per day, worked out from the recorded power.

use crate::{DAY_MS, Result, Store};
use macmetry_core::Metric;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The power minutes are kept a little longer than the rest, so a 31-day month is still whole on its last day.
pub const ENERGY_RETENTION_MS: u64 = 32 * DAY_MS;

/// What a day's energy was worked out from. The two are never added together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnergyBasis {
    /// The power of the whole Mac.
    System,
    /// Only the parts that report theirs, such as the processor and the graphics: less than the Mac draws.
    Parts,
}

/// The energy of one day, counted from the Unix epoch in the person's time zone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DayEnergy {
    pub day: u32,
    pub kwh: f64,
    /// How many minutes of the day were recorded. The rest is missing, not zero.
    pub minutes: u32,
    pub basis: EnergyBasis,
}

#[derive(Debug, Clone, Copy, Default)]
struct Sum {
    joules: f64,
    minutes: u32,
}

impl Store {
    /// The energy of each recorded day since `from_ms`. Each recorded minute counts its average power for 60 s.
    /// `offset_ms` moves the start of the day to the person's midnight.
    ///
    /// A day is worked out from the power of the whole Mac when that covers nearly as many minutes as the parts do,
    /// and from the parts otherwise.
    pub fn daily_energy(&self, from_ms: u64, offset_ms: i64) -> Result<Vec<DayEnergy>> {
        let offset = offset_ms.clamp(-(DAY_MS as i64), DAY_MS as i64);
        let mut statement = self.conn.prepare(
            "SELECT (ts + ?1) / 86400000, metric = ?2, SUM(avg * 60), COUNT(*) FROM minutes
             WHERE metric IN (?2, ?3) AND ts >= ?4 GROUP BY 1, 2",
        )?;
        let rows = statement.query_map(
            params![
                offset,
                Metric::PowerSystem.key(),
                Metric::PowerParts.key(),
                i64::try_from(from_ms).unwrap_or(i64::MAX)
            ],
            |row| {
                let sum = Sum { joules: row.get::<_, f64>(2)?.max(0.0), minutes: row.get(3)? };
                Ok((row.get::<_, u32>(0)?, row.get::<_, bool>(1)?, sum))
            },
        )?;
        let mut days: BTreeMap<u32, (Sum, Sum)> = BTreeMap::new();
        for row in rows {
            let (day, whole, sum) = row?;
            let entry = days.entry(day).or_default();
            *(if whole { &mut entry.0 } else { &mut entry.1 }) = sum;
        }
        Ok(days
            .into_iter()
            .map(|(day, (system, parts))| {
                let whole = system.minutes > 0 && system.minutes * 10 >= parts.minutes * 9;
                let (sum, basis) = if whole { (system, EnergyBasis::System) } else { (parts, EnergyBasis::Parts) };
                DayEnergy { day, kwh: sum.joules / 3_600_000.0, minutes: sum.minutes, basis }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    fn open() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        (dir, store)
    }

    fn insert(store: &Store, ts: u64, metric: Metric, watts: f64) {
        store
            .conn
            .execute(
                "INSERT INTO minutes (ts, metric, avg, min, max, n) VALUES (?1, ?2, ?3, 0, 0, 60)",
                params![ts as i64, metric.key(), watts],
            )
            .unwrap();
    }

    #[test]
    fn sixty_minutes_at_100_watts_are_a_tenth_of_a_kilowatt_hour() {
        let (_dir, store) = open();
        for minute in 0..60 {
            insert(&store, DAY_MS * 10 + minute * MIN, Metric::PowerParts, 100.0);
        }
        let days = store.daily_energy(0, 0).unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!((days[0].day, days[0].minutes, days[0].basis), (10, 60, EnergyBasis::Parts));
        assert!((days[0].kwh - 0.1).abs() < 1e-12);
    }

    #[test]
    fn the_whole_macs_power_wins_and_the_two_are_never_added() {
        let (_dir, store) = open();
        for minute in 0..10 {
            insert(&store, DAY_MS * 10 + minute * MIN, Metric::PowerParts, 40.0);
            insert(&store, DAY_MS * 10 + minute * MIN, Metric::PowerSystem, 60.0);
        }
        let days = store.daily_energy(0, 0).unwrap();
        assert_eq!(days[0].basis, EnergyBasis::System);
        assert!((days[0].kwh - 60.0 * 600.0 / 3_600_000.0).abs() < 1e-12);
    }

    #[test]
    fn a_few_minutes_of_the_whole_mac_do_not_stand_for_the_day() {
        let (_dir, store) = open();
        for minute in 0..100 {
            insert(&store, DAY_MS * 10 + minute * MIN, Metric::PowerParts, 40.0);
        }
        insert(&store, DAY_MS * 10, Metric::PowerSystem, 60.0);
        insert(&store, DAY_MS * 11, Metric::PowerSystem, 60.0);
        let days = store.daily_energy(0, 0).unwrap();
        assert_eq!(
            days.iter().map(|d| (d.basis, d.minutes)).collect::<Vec<_>>(),
            [(EnergyBasis::Parts, 100), (EnergyBasis::System, 1)]
        );
    }

    #[test]
    fn days_follow_the_persons_midnight_and_the_range() {
        let (_dir, store) = open();
        insert(&store, DAY_MS * 10 - MIN, Metric::PowerParts, 10.0);
        insert(&store, DAY_MS * 10, Metric::PowerParts, 10.0);
        assert_eq!(store.daily_energy(0, 0).unwrap().len(), 2);
        assert_eq!(store.daily_energy(0, 3_600_000).unwrap().len(), 1);
        assert_eq!(store.daily_energy(DAY_MS * 10, 0).unwrap().len(), 1);
        assert!(store.daily_energy(DAY_MS * 20, 0).unwrap().is_empty());
    }

    #[test]
    fn power_minutes_outlive_the_others_by_two_days() {
        let (_dir, store) = open();
        let now = DAY_MS * 100;
        let old = now - 31 * DAY_MS;
        insert(&store, old, Metric::PowerParts, 10.0);
        insert(&store, old, Metric::PowerSystem, 10.0);
        insert(&store, old, Metric::CpuTotal, 10.0);
        insert(&store, now - 33 * DAY_MS, Metric::PowerParts, 10.0);
        store.maintain(now).unwrap();
        let left: u32 = store.conn.query_row("SELECT COUNT(*) FROM minutes", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 2);
    }
}
