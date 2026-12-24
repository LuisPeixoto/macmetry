//! The usual values of a metric or an app, from the recorded history.

use crate::{Result, Store};
use macmetry_core::Metric;
use macmetry_core::baseline::{Normal, normal_at};
use rusqlite::params;
use std::collections::HashMap;

const HOUR_MS: u64 = 3_600_000;
const DAY_MS: u64 = 24 * HOUR_MS;
/// How far back "usual" looks. The minute history keeps no more than this.
const LOOK_BACK_DAYS: u64 = 30;

/// The stretches of time that fall in the hour of `ts_ms` on each of the days looked back at, so only those are read.
/// Both tables are keyed by time first.
fn same_hour(ts_ms: u64, offset_ms: i64) -> impl Iterator<Item = (i64, i64)> {
    let local = ts_ms.saturating_add_signed(offset_ms);
    let start = (local - local % HOUR_MS).saturating_add_signed(-offset_ms);
    (1..=LOOK_BACK_DAYS).filter_map(move |day| {
        let from = start.checked_sub(day * DAY_MS)?;
        Some((from as i64, (from + HOUR_MS - 1) as i64))
    })
}

type Points = Vec<(u64, f64)>;

/// What an app usually uses: its CPU and its memory.
pub type AppNormal = (Option<Normal>, Option<Normal>);

impl Store {
    /// What this Mac usually shows for each of `metrics` at the hour of `ts_ms`. A metric without enough days is
    /// left out.
    pub fn normals(&self, metrics: &[Metric], ts_ms: u64, offset_ms: i64) -> Result<HashMap<Metric, Normal>> {
        let mut statement = self.conn.prepare("SELECT ts, metric, avg FROM minutes WHERE ts BETWEEN ?1 AND ?2")?;
        let wanted: HashMap<&str, Metric> = metrics.iter().map(|m| (m.key(), *m)).collect();
        let mut points: HashMap<Metric, Vec<(u64, f64)>> = HashMap::new();
        for (from, to) in same_hour(ts_ms, offset_ms) {
            let mut rows = statement.query(params![from, to])?;
            while let Some(row) = rows.next()? {
                if let Some(metric) = wanted.get(row.get_ref(1)?.as_str().unwrap_or_default()) {
                    points.entry(*metric).or_default().push((row.get::<_, i64>(0)?.max(0) as u64, row.get(2)?));
                }
            }
        }
        Ok(points.into_iter().filter_map(|(m, p)| Some((m, normal_at(&p, ts_ms, offset_ms)?))).collect())
    }

    /// The CPU and memory each of `apps` usually uses at the hour of `ts_ms`. Only the times an app was among the
    /// heaviest are stored, so this leans high, which errs towards saying nothing.
    pub fn app_normals(&self, apps: &[&str], ts_ms: u64, offset_ms: i64) -> Result<HashMap<String, AppNormal>> {
        if !self.has_table("app_usage")? {
            return Ok(HashMap::new());
        }
        let mut statement =
            self.conn.prepare("SELECT slot, app, cpu_avg, memory_avg FROM app_usage WHERE slot BETWEEN ?1 AND ?2")?;
        let mut points: HashMap<&str, (Points, Points)> = apps.iter().map(|a| (*a, Default::default())).collect();
        for (from, to) in same_hour(ts_ms, offset_ms) {
            let mut rows = statement.query(params![from, to])?;
            while let Some(row) = rows.next()? {
                if let Some((cpu, memory)) = points.get_mut(row.get_ref(1)?.as_str().unwrap_or_default()) {
                    let at = row.get::<_, i64>(0)?.max(0) as u64;
                    cpu.push((at, row.get(2)?));
                    memory.push((at, row.get(3)?));
                }
            }
        }
        Ok(points
            .into_iter()
            .map(|(app, (cpu, memory))| {
                let usual = (normal_at(&cpu, ts_ms, offset_ms), normal_at(&memory, ts_ms, offset_ms));
                (app.to_string(), usual)
            })
            .filter(|(_, usual)| usual.0.is_some() || usual.1.is_some())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SLOT_MS;
    use macmetry_core::apps::AppReading;

    const DAY: u64 = 86_400_000;

    #[test]
    fn reads_the_usual_of_a_metric_and_an_app() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        for day in 1..=6 {
            let at = day * DAY;
            store
                .conn
                .execute(
                    "INSERT INTO minutes (ts, metric, avg, min, max, n) VALUES (?1, ?2, 20, 20, 20, 60)",
                    params![at as i64, Metric::CpuTotal.key()],
                )
                .unwrap();
            let reading = AppReading {
                name: "A".into(),
                cpu_pct: 5.0,
                memory_bytes: 100,
                read_bytes: 0,
                written_bytes: 0,
                energy_j: None,
            };
            store.record_apps(at / SLOT_MS * SLOT_MS, &[reading]).unwrap();
        }
        let now = 7 * DAY + 1_000;
        let normals = store.normals(&[Metric::CpuTotal, Metric::TempCpu], now, 0).unwrap();
        assert_eq!(normals[&Metric::CpuTotal].median, 20.0);
        assert_eq!(normals.len(), 1);
        let apps = store.app_normals(&["A", "B"], now, 0).unwrap();
        let (cpu, memory) = apps["A"];
        assert_eq!((cpu.unwrap().median, memory.unwrap().median), (5.0, 100.0));
        assert_eq!(apps.len(), 1);
        assert!(store.normals(&[Metric::CpuTotal], now + HOUR_MS, 0).unwrap().is_empty(), "another hour");
    }
}
