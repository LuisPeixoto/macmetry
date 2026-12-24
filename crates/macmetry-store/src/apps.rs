//! What each app used over time: one row per app and five-minute slot, so a past spike can be traced to an app. Only
//! names and numbers are kept, never paths, arguments or users.

use crate::{DAY_MS, MINUTE_RETENTION_MS, Result, Store, StoreError};
use macmetry_core::Metric;
use macmetry_core::apps::AppReading;
use macmetry_core::trend::steady_growth;
use rusqlite::{params, params_from_iter};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The length of one stored slot.
pub const SLOT_MS: u64 = 5 * 60_000;
/// App rows are kept as long as the minute history.
pub const APP_RETENTION_MS: u64 = MINUTE_RETENTION_MS;
/// The most points or apps a query returns.
const MAX_ROWS: usize = 2_000;
/// An app must have grown for at least this long to be called growing.
const GROWTH_SPAN_MS: u64 = 60 * 60_000;
/// ...and by at least this much.
const GROWTH_BYTES: f64 = 256.0 * 1024.0 * 1024.0;

pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS app_usage (
    slot INTEGER NOT NULL, app TEXT NOT NULL,
    cpu_avg REAL NOT NULL, cpu_max REAL NOT NULL,
    memory_avg REAL NOT NULL, memory_max INTEGER NOT NULL,
    read_bytes INTEGER NOT NULL, written_bytes INTEGER NOT NULL,
    n INTEGER NOT NULL,
    energy_mj INTEGER,
    PRIMARY KEY (slot, app)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS app_usage_by_app ON app_usage (app, slot);";

/// One point of an app's history.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AppPoint {
    pub ts_ms: u64,
    pub cpu_avg: f64,
    pub cpu_max: f64,
    pub memory_avg: f64,
    pub memory_max: u64,
    pub read_bytes: u64,
    pub written_bytes: u64,
    /// Joules; `None` where the Mac does not count energy.
    pub energy_j: Option<f64>,
}

/// An app's figures added over a range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppTotal {
    pub name: String,
    pub cpu_avg: f64,
    pub cpu_max: f64,
    pub memory_max: u64,
    pub read_bytes: u64,
    pub written_bytes: u64,
    pub energy_j: Option<f64>,
}

/// The energy of one app over a range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppEnergy {
    pub name: String,
    pub energy_j: f64,
    /// How long the app was recorded, for its average power.
    pub seconds: u64,
}

/// An app whose memory only climbed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppGrowth {
    pub name: String,
    pub growth_bytes: u64,
    /// What it held at the end of the range.
    pub memory_bytes: u64,
}

/// What to rank apps by when asking who was behind something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMeasure {
    Cpu,
    Memory,
    Read,
    Written,
}

/// What one app was using around one moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppAt {
    pub name: String,
    pub cpu_pct: f64,
    pub memory_bytes: u64,
    pub read_bytes: u64,
    pub written_bytes: u64,
}

/// Bytes moved on one day (counted from the Unix epoch, in the time zone asked for).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DayBytes {
    pub day: u32,
    pub bytes: u64,
}

fn int(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn unsigned(v: i64) -> u64 {
    u64::try_from(v).unwrap_or(0)
}

impl Store {
    fn has_apps(&self) -> Result<bool> {
        self.has_table("app_usage")
    }

    /// The energy column, or `NULL` for a history last written by an older version, opened read only.
    fn energy_column(&self) -> Result<&'static str> {
        let recorded: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info('app_usage') WHERE name = 'energy_mj')",
            [],
            |row| row.get(0),
        )?;
        Ok(if recorded { "energy_mj" } else { "NULL" })
    }

    /// Adds what an older version's table lacks.
    pub(crate) fn migrate_apps(&self) -> Result<()> {
        self.conn.execute_batch(SCHEMA)?;
        if self.energy_column()? == "NULL" {
            self.conn.execute_batch("ALTER TABLE app_usage ADD COLUMN energy_mj INTEGER")?;
        }
        Ok(())
    }

    /// Adds one reading of the busiest apps to the slot `ts_ms` falls in.
    pub fn record_apps(&self, ts_ms: u64, apps: &[AppReading]) -> Result<()> {
        let slot = int(ts_ms / SLOT_MS * SLOT_MS);
        let transaction = self.conn.unchecked_transaction()?;
        {
            let mut statement = transaction.prepare_cached(
                "INSERT INTO app_usage (slot, app, cpu_avg, cpu_max, memory_avg, memory_max, read_bytes, written_bytes, n, energy_mj)
                 VALUES (?1, ?2, ?3, ?3, ?4, ?5, ?6, ?7, 1, ?8)
                 ON CONFLICT (slot, app) DO UPDATE SET
                    cpu_avg = (cpu_avg * n + excluded.cpu_avg) / (n + 1),
                    cpu_max = max(cpu_max, excluded.cpu_max),
                    memory_avg = (memory_avg * n + excluded.memory_avg) / (n + 1),
                    memory_max = max(memory_max, excluded.memory_max),
                    read_bytes = read_bytes + excluded.read_bytes,
                    written_bytes = written_bytes + excluded.written_bytes,
                    energy_mj = CASE WHEN energy_mj IS NULL AND excluded.energy_mj IS NULL THEN NULL
                        ELSE COALESCE(energy_mj, 0) + COALESCE(excluded.energy_mj, 0) END,
                    n = n + 1",
            )?;
            for app in apps.iter().filter(|a| a.cpu_pct.is_finite()) {
                statement.execute(params![
                    slot,
                    app.name,
                    app.cpu_pct,
                    app.memory_bytes as f64,
                    int(app.memory_bytes),
                    int(app.read_bytes),
                    int(app.written_bytes),
                    app.energy_j.filter(|j| j.is_finite()).map(|j| int((j.max(0.0) * 1000.0).round() as u64)),
                ])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// One app between two times, in steps of at least one slot and at most `max_points` points.
    pub fn app_series(&self, app: &str, from_ms: u64, to_ms: u64, max_points: usize) -> Result<Vec<AppPoint>> {
        if from_ms >= to_ms {
            return Err(StoreError::Invalid("The start of the range must be before its end.".into()));
        }
        if !self.has_apps()? {
            return Ok(Vec::new());
        }
        let max_points = max_points.clamp(1, MAX_ROWS) as u64;
        let step = (to_ms - from_ms).div_ceil(max_points).max(SLOT_MS).div_ceil(SLOT_MS) * SLOT_MS;
        let energy = self.energy_column()?;
        let mut statement = self.conn.prepare(&format!(
            "SELECT (slot / ?1) * ?1, SUM(cpu_avg * n) / SUM(n), MAX(cpu_max), SUM(memory_avg * n) / SUM(n),
                    MAX(memory_max), SUM(read_bytes), SUM(written_bytes), SUM({energy})
             FROM app_usage WHERE app = ?2 AND slot >= ?3 AND slot <= ?4 GROUP BY slot / ?1 ORDER BY 1"
        ))?;
        let rows = statement.query_map(params![int(step), app, int(from_ms), int(to_ms)], |row| {
            Ok(AppPoint {
                ts_ms: unsigned(row.get(0)?),
                cpu_avg: row.get(1)?,
                cpu_max: row.get(2)?,
                memory_avg: row.get(3)?,
                memory_max: unsigned(row.get(4)?),
                read_bytes: unsigned(row.get(5)?),
                written_bytes: unsigned(row.get(6)?),
                energy_j: row.get::<_, Option<i64>>(7)?.map(|mj| unsigned(mj) as f64 / 1000.0),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Each app's totals between two times, the ones that wrote the most first.
    pub fn app_totals(&self, from_ms: u64, to_ms: u64, limit: usize) -> Result<Vec<AppTotal>> {
        if !self.has_apps()? {
            return Ok(Vec::new());
        }
        let energy = self.energy_column()?;
        let mut statement = self.conn.prepare(&format!(
            "SELECT app, SUM(cpu_avg * n) / SUM(n), MAX(cpu_max), MAX(memory_max), SUM(read_bytes), SUM(written_bytes),
                    SUM({energy})
             FROM app_usage WHERE slot >= ?1 AND slot <= ?2 GROUP BY app
             ORDER BY SUM(written_bytes) DESC, app LIMIT ?3"
        ))?;
        let rows = statement.query_map(
            params![int(from_ms / SLOT_MS * SLOT_MS), int(to_ms), int(limit.clamp(1, MAX_ROWS) as u64)],
            |row| {
                Ok(AppTotal {
                    name: row.get(0)?,
                    cpu_avg: row.get(1)?,
                    cpu_max: row.get(2)?,
                    memory_max: unsigned(row.get(3)?),
                    read_bytes: unsigned(row.get(4)?),
                    written_bytes: unsigned(row.get(5)?),
                    energy_j: row.get::<_, Option<i64>>(6)?.map(|mj| unsigned(mj) as f64 / 1000.0),
                })
            },
        )?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The apps that used the most energy between two times. Empty where the Mac does not count it.
    pub fn app_energy(&self, from_ms: u64, to_ms: u64, limit: usize) -> Result<Vec<AppEnergy>> {
        if !self.has_apps()? || self.energy_column()? == "NULL" {
            return Ok(Vec::new());
        }
        let mut statement = self.conn.prepare(
            "SELECT app, SUM(energy_mj), SUM(n) FROM app_usage
             WHERE slot >= ?1 AND slot <= ?2 AND energy_mj IS NOT NULL GROUP BY app
             HAVING SUM(energy_mj) > 0 ORDER BY SUM(energy_mj) DESC, app LIMIT ?3",
        )?;
        let rows = statement.query_map(
            params![int(from_ms / SLOT_MS * SLOT_MS), int(to_ms), int(limit.clamp(1, MAX_ROWS) as u64)],
            |row| {
                Ok(AppEnergy {
                    name: row.get(0)?,
                    energy_j: unsigned(row.get(1)?) as f64 / 1000.0,
                    // Each reading covers the minute between two of them.
                    seconds: unsigned(row.get(2)?) * 60,
                })
            },
        )?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Who was heaviest, by `measure`, in the five-minute slot `ts_ms` falls in. Empty when the apps were not being
    /// recorded then. CPU is the slot's average, so a spike shorter than that reads lower than it was.
    pub fn apps_at(&self, ts_ms: u64, measure: AppMeasure, limit: usize) -> Result<Vec<AppAt>> {
        if !self.has_apps()? {
            return Ok(Vec::new());
        }
        let column = match measure {
            AppMeasure::Cpu => "cpu_avg",
            AppMeasure::Memory => "memory_avg",
            AppMeasure::Read => "read_bytes",
            AppMeasure::Written => "written_bytes",
        };
        let mut statement = self.conn.prepare(&format!(
            "SELECT app, cpu_avg, memory_avg, read_bytes, written_bytes FROM app_usage
             WHERE slot = ?1 AND {column} > 0 ORDER BY {column} DESC, app LIMIT ?2"
        ))?;
        let rows = statement.query_map(
            params![int(ts_ms / SLOT_MS * SLOT_MS), int(limit.clamp(1, MAX_ROWS) as u64)],
            |row| {
                Ok(AppAt {
                    name: row.get(0)?,
                    cpu_pct: row.get(1)?,
                    memory_bytes: row.get::<_, f64>(2)?.max(0.0) as u64,
                    read_bytes: unsigned(row.get(3)?),
                    written_bytes: unsigned(row.get(4)?),
                })
            },
        )?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The apps whose memory only climbed between two times, the biggest climb first.
    pub fn growing_apps(&self, from_ms: u64, to_ms: u64) -> Result<Vec<AppGrowth>> {
        if !self.has_apps()? {
            return Ok(Vec::new());
        }
        let mut statement = self.conn.prepare(
            "SELECT app, slot, memory_avg FROM app_usage WHERE slot >= ?1 AND slot <= ?2 ORDER BY app, slot",
        )?;
        let mut series: BTreeMap<String, Vec<(u64, f64)>> = BTreeMap::new();
        let rows = statement.query_map(params![int(from_ms), int(to_ms)], |row| {
            Ok((row.get::<_, String>(0)?, unsigned(row.get(1)?), row.get::<_, f64>(2)?))
        })?;
        for row in rows {
            let (app, slot, memory) = row?;
            series.entry(app).or_default().push((slot, memory));
        }
        let mut growing: Vec<AppGrowth> = series
            .into_iter()
            .filter_map(|(name, points)| {
                let growth = steady_growth(&points, GROWTH_SPAN_MS, GROWTH_BYTES)?;
                let memory = points.last()?.1;
                Some(AppGrowth { name, growth_bytes: growth as u64, memory_bytes: memory as u64 })
            })
            .collect();
        growing.sort_by(|a, b| b.growth_bytes.cmp(&a.growth_bytes).then_with(|| a.name.cmp(&b.name)));
        Ok(growing)
    }

    /// What was written (or read) per day, from the recorded rates: each recorded minute counts its average for 60 s,
    /// so time macmetry was not running is missing rather than guessed. `offset_ms` moves the start of the day to the
    /// person's midnight.
    pub fn daily_bytes(&self, metric: Metric, from_ms: u64, offset_ms: i64) -> Result<Vec<DayBytes>> {
        let offset = offset_ms.clamp(-(DAY_MS as i64), DAY_MS as i64);
        let mut statement = self.conn.prepare(
            "SELECT (ts + ?1) / 86400000, SUM(avg * 60) FROM minutes
             WHERE metric = ?2 AND ts >= ?3 GROUP BY 1 ORDER BY 1",
        )?;
        let rows = statement.query_map(
            params_from_iter([
                rusqlite::types::Value::Integer(offset),
                rusqlite::types::Value::Text(metric.key().to_string()),
                rusqlite::types::Value::Integer(int(from_ms)),
            ]),
            |row| Ok(DayBytes { day: row.get(0)?, bytes: row.get::<_, f64>(1)?.max(0.0) as u64 }),
        )?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Forgets what every app used, and keeps the rest of the history.
    pub fn clear_apps(&self) -> Result<()> {
        if self.has_apps()? {
            self.conn.execute_batch("DELETE FROM app_usage;")?;
        }
        if self.has_table("app_network")? {
            self.conn.execute_batch("DELETE FROM app_network;")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    fn reading(name: &str, cpu: f64, memory: u64, written: u64) -> AppReading {
        AppReading {
            name: name.into(),
            cpu_pct: cpu,
            memory_bytes: memory,
            read_bytes: 1,
            written_bytes: written,
            energy_j: None,
        }
    }

    fn open() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        (dir, store)
    }

    #[test]
    fn readings_of_one_slot_are_averaged_and_bytes_added() {
        let (_dir, store) = open();
        store.record_apps(SLOT_MS * 10, &[reading("A", 10.0, 100, 5)]).unwrap();
        store.record_apps(SLOT_MS * 10 + MIN, &[reading("A", 30.0, 300, 7)]).unwrap();
        let points = store.app_series("A", 0, SLOT_MS * 20, 100).unwrap();
        assert_eq!(points.len(), 1);
        let p = points[0];
        assert_eq!((p.cpu_avg, p.cpu_max, p.memory_avg, p.memory_max), (20.0, 30.0, 200.0, 300));
        assert_eq!((p.written_bytes, p.read_bytes), (12, 2));
    }

    #[test]
    fn totals_order_by_what_was_written_and_wide_ranges_are_stepped() {
        let (_dir, store) = open();
        for slot in 1..=10 {
            store
                .record_apps(SLOT_MS * slot, &[reading("quiet", 1.0, 50, 1), reading("writer", 2.0, 40, 900)])
                .unwrap();
        }
        let totals = store.app_totals(0, SLOT_MS * 20, 10).unwrap();
        assert_eq!(totals.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["writer", "quiet"]);
        assert_eq!(totals[0].written_bytes, 9_000);
        assert_eq!(store.app_totals(0, SLOT_MS * 20, 1).unwrap().len(), 1);
        let coarse = store.app_series("writer", 0, SLOT_MS * 20, 2).unwrap();
        assert!(coarse.len() <= 3, "{}", coarse.len());
        assert_eq!(coarse.iter().map(|p| p.written_bytes).sum::<u64>(), 9_000, "nothing is lost when stepping");
        assert!(store.app_series("writer", 5, 5, 10).is_err());
    }

    #[test]
    fn says_who_was_behind_a_moment_by_what_is_asked() {
        let (_dir, store) = open();
        store.record_apps(SLOT_MS * 4, &[reading("busy", 80.0, 10, 0), reading("big", 1.0, 900, 5)]).unwrap();
        store.record_apps(SLOT_MS * 5, &[reading("later", 99.0, 1, 1)]).unwrap();
        let names = |measure| {
            let at = store.apps_at(SLOT_MS * 4 + 90_000, measure, 5).unwrap();
            at.into_iter().map(|a| a.name).collect::<Vec<_>>()
        };
        assert_eq!(names(AppMeasure::Cpu), ["busy", "big"]);
        assert_eq!(names(AppMeasure::Memory), ["big", "busy"]);
        assert_eq!(names(AppMeasure::Written), ["big"], "nothing written is not a cause");
        assert!(store.apps_at(SLOT_MS * 9, AppMeasure::Cpu, 5).unwrap().is_empty());
    }

    #[test]
    fn only_an_app_that_keeps_climbing_is_growing() {
        let (_dir, store) = open();
        let mib = 1u64 << 20;
        for i in 0..24u64 {
            let leak = reading("leak", 1.0, (500 + i * 40) * mib, 0);
            let bouncy = reading("bouncy", 1.0, if i % 2 == 0 { 200 * mib } else { 900 * mib }, 0);
            store.record_apps(SLOT_MS * (i + 1), &[leak, bouncy]).unwrap();
        }
        let growing = store.growing_apps(0, SLOT_MS * 30).unwrap();
        assert_eq!(growing.len(), 1);
        assert_eq!(growing[0].name, "leak");
        assert!(growing[0].growth_bytes >= 256 * mib && growing[0].memory_bytes > 1_300 * mib);
    }

    #[test]
    fn old_rows_go_and_clearing_forgets_apps_only() {
        let (_dir, store) = open();
        store.record_apps(SLOT_MS, &[reading("A", 1.0, 1, 1)]).unwrap();
        store.maintain(SLOT_MS + APP_RETENTION_MS + SLOT_MS).unwrap();
        assert!(store.app_totals(0, u64::MAX / 2, 10).unwrap().is_empty());
        store.record_apps(SLOT_MS, &[reading("A", 1.0, 1, 1)]).unwrap();
        store.clear_apps().unwrap();
        assert!(store.app_totals(0, SLOT_MS * 2, 10).unwrap().is_empty());
        store.record_apps(SLOT_MS, &[reading("A", 1.0, 1, 1)]).unwrap();
        store.clear().unwrap();
        assert!(store.app_totals(0, SLOT_MS * 2, 10).unwrap().is_empty());
    }

    #[test]
    fn a_history_from_before_has_no_apps() {
        let (dir, store) = open();
        store.conn.execute("DROP TABLE app_usage", []).unwrap();
        drop(store);
        let store = Store::open_read_only(&dir.path().join("h.sqlite")).unwrap();
        assert!(store.app_series("A", 0, 1_000_000, 10).unwrap().is_empty());
        assert!(store.app_totals(0, 1_000_000, 10).unwrap().is_empty());
        assert!(store.growing_apps(0, 1_000_000).unwrap().is_empty());
    }

    #[test]
    fn energy_is_added_where_counted_and_stays_unknown_elsewhere() {
        let (_dir, store) = open();
        let used = |name: &str, joules: Option<f64>| AppReading { energy_j: joules, ..reading(name, 1.0, 1, 0) };
        store.record_apps(SLOT_MS * 10, &[used("A", Some(30.0)), used("B", None), used("C", Some(5.0))]).unwrap();
        store.record_apps(SLOT_MS * 10 + MIN, &[used("A", Some(12.5)), used("B", None)]).unwrap();
        let totals = store.app_energy(0, SLOT_MS * 20, 10).unwrap();
        assert_eq!(
            totals.iter().map(|a| (a.name.as_str(), a.energy_j, a.seconds)).collect::<Vec<_>>(),
            [("A", 42.5, 120), ("C", 5.0, 60)]
        );
        assert_eq!(store.app_series("A", 0, SLOT_MS * 20, 10).unwrap()[0].energy_j, Some(42.5));
        assert_eq!(store.app_series("B", 0, SLOT_MS * 20, 10).unwrap()[0].energy_j, None);
    }

    #[test]
    fn a_history_without_the_energy_column_is_read_and_then_upgraded() {
        let (dir, store) = open();
        store.record_apps(SLOT_MS * 10, &[reading("A", 1.0, 1, 0)]).unwrap();
        store.conn.execute("ALTER TABLE app_usage DROP COLUMN energy_mj", []).unwrap();
        drop(store);
        let path = dir.path().join("h.sqlite");
        let old = Store::open_read_only(&path).unwrap();
        assert_eq!(old.app_series("A", 0, SLOT_MS * 20, 10).unwrap()[0].energy_j, None);
        assert_eq!(old.app_totals(0, SLOT_MS * 20, 10).unwrap()[0].energy_j, None);
        assert!(old.app_energy(0, SLOT_MS * 20, 10).unwrap().is_empty());
        drop(old);
        let upgraded = Store::open(&path).unwrap();
        upgraded.record_apps(SLOT_MS * 10, &[AppReading { energy_j: Some(2.0), ..reading("A", 1.0, 1, 0) }]).unwrap();
        assert_eq!(upgraded.app_series("A", 0, SLOT_MS * 20, 10).unwrap()[0].energy_j, Some(2.0));
    }

    #[test]
    fn daily_bytes_follow_the_persons_midnight() {
        let (_dir, store) = open();
        let insert = |ts: u64, bps: f64| {
            store
                .conn
                .execute(
                    "INSERT INTO minutes (ts, metric, avg, min, max, n) VALUES (?1, 'disk.write_bps', ?2, 0, 0, 60)",
                    params![ts as i64, bps],
                )
                .unwrap();
        };
        insert(DAY_MS * 10 - MIN, 100.0);
        insert(DAY_MS * 10, 10.0);
        let utc = store.daily_bytes(Metric::DiskWriteBps, 0, 0).unwrap();
        assert_eq!(utc.iter().map(|d| (d.day, d.bytes)).collect::<Vec<_>>(), [(9, 6_000), (10, 600)]);
        let ahead = store.daily_bytes(Metric::DiskWriteBps, 0, MIN as i64 * 60).unwrap();
        assert_eq!(ahead.len(), 1, "both minutes fall on the same day an hour ahead");
    }
}
