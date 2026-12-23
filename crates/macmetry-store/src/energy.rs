//! Energy per day, worked out from the recorded power.

use crate::{DAY_MS, Result, Store};
use macmetry_core::Metric;
use macmetry_core::series::rfc3339;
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

/// The most days a report covers; the power history is not kept longer.
pub const MAX_REPORT_DAYS: u32 = 31;

/// One day of an [`EnergyReport`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportDay {
    /// The date where the person is, as `2026-12-23`.
    pub date: String,
    pub kwh: f64,
    pub hours_recorded: f64,
    pub basis: EnergyBasis,
}

/// The energy of the last days, as the command line and the assistant are told it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnergyReport {
    pub days: Vec<ReportDay>,
    pub total_kwh: f64,
    /// Some day counts only the parts that report their power, so the Mac used more than this.
    pub partial: bool,
    /// Only when the person gave a price in the app.
    pub cost: Option<f64>,
    pub currency: Option<String>,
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

impl Store {
    /// The energy of the last `days` days, today included, with its cost when there is a price per kWh.
    pub fn energy_report(
        &self,
        now_ms: u64,
        offset_ms: i64,
        days: u32,
        price: Option<(f64, String)>,
    ) -> Result<EnergyReport> {
        let today = (now_ms as i64 + offset_ms).max(0) as u64 / DAY_MS;
        let first = today.saturating_sub(u64::from(days.clamp(1, MAX_REPORT_DAYS) - 1));
        let days: Vec<ReportDay> = self
            .daily_energy((first * DAY_MS).saturating_add_signed(-offset_ms), offset_ms)?
            .into_iter()
            .map(|d| ReportDay {
                date: rfc3339(u64::from(d.day) * DAY_MS).chars().take(10).collect(),
                kwh: d.kwh,
                hours_recorded: f64::from(d.minutes) / 60.0,
                basis: d.basis,
            })
            .collect();
        let total_kwh = days.iter().map(|d| d.kwh).sum();
        Ok(EnergyReport {
            partial: days.iter().any(|d| d.basis == EnergyBasis::Parts),
            cost: price.as_ref().map(|(per_kwh, _)| per_kwh * total_kwh),
            currency: price.map(|(_, currency)| currency).filter(|c| !c.is_empty()),
            days,
            total_kwh,
        })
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
    fn a_report_covers_the_last_days_and_costs_them_only_with_a_price() {
        let (_dir, store) = open();
        for day in [8, 9, 10] {
            insert(&store, DAY_MS * day + 3_600_000 * 12, Metric::PowerParts, 60.0);
        }
        let report = store.energy_report(DAY_MS * 10 + 3_600_000 * 13, 0, 2, Some((2.0, "BRL".into()))).unwrap();
        assert_eq!(report.days.iter().map(|d| d.date.as_str()).collect::<Vec<_>>(), ["1970-01-10", "1970-01-11"]);
        assert!((report.total_kwh - 0.002).abs() < 1e-12);
        assert!((report.cost.unwrap() - 0.004).abs() < 1e-12);
        assert_eq!((report.currency.as_deref(), report.partial), (Some("BRL"), true));
        let free = store.energy_report(DAY_MS * 10, 0, 31, None).unwrap();
        assert_eq!((free.cost, free.currency), (None, None));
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
