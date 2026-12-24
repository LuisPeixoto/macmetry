//! The usual values of a metric or an app, from the recorded history.

use crate::{Result, Store};
use macmetry_core::Metric;
use macmetry_core::baseline::{Normal, normal_at};
use rusqlite::params;

/// How far back "usual" looks. The minute history keeps no more than this.
const LOOK_BACK_MS: u64 = 30 * 86_400_000;

impl Store {
    /// What this Mac usually shows for `metric` at the hour of `ts_ms`. `None` while there are not enough days.
    pub fn normal(&self, metric: Metric, ts_ms: u64, offset_ms: i64) -> Result<Option<Normal>> {
        let mut statement =
            self.conn.prepare("SELECT ts, avg FROM minutes WHERE metric = ?1 AND ts >= ?2 AND ts <= ?3")?;
        let points = statement
            .query_map(params![metric.key(), ts_ms.saturating_sub(LOOK_BACK_MS) as i64, ts_ms as i64], |row| {
                Ok((row.get::<_, i64>(0)?.max(0) as u64, row.get::<_, f64>(1)?))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(normal_at(&points, ts_ms, offset_ms))
    }

    /// The CPU and memory `app` usually uses at the hour of `ts_ms`. Only the times it was among the heaviest apps are
    /// stored, so this leans high, which errs towards saying nothing.
    pub fn app_normal(&self, app: &str, ts_ms: u64, offset_ms: i64) -> Result<(Option<Normal>, Option<Normal>)> {
        if !self.has_table("app_usage")? {
            return Ok((None, None));
        }
        let mut statement = self
            .conn
            .prepare("SELECT slot, cpu_avg, memory_avg FROM app_usage WHERE app = ?1 AND slot >= ?2 AND slot <= ?3")?;
        let rows = statement
            .query_map(params![app, ts_ms.saturating_sub(LOOK_BACK_MS) as i64, ts_ms as i64], |row| {
                Ok((row.get::<_, i64>(0)?.max(0) as u64, row.get::<_, f64>(1)?, row.get::<_, f64>(2)?))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let cpu: Vec<(u64, f64)> = rows.iter().map(|r| (r.0, r.1)).collect();
        let memory: Vec<(u64, f64)> = rows.iter().map(|r| (r.0, r.2)).collect();
        Ok((normal_at(&cpu, ts_ms, offset_ms), normal_at(&memory, ts_ms, offset_ms)))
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
        let now = 7 * DAY;
        assert_eq!(store.normal(Metric::CpuTotal, now, 0).unwrap().unwrap().median, 20.0);
        assert_eq!(store.normal(Metric::TempCpu, now, 0).unwrap(), None);
        let (cpu, memory) = store.app_normal("A", now, 0).unwrap();
        assert_eq!((cpu.unwrap().median, memory.unwrap().median), (5.0, 100.0));
        assert_eq!(store.app_normal("B", now, 0).unwrap(), (None, None));
    }
}
