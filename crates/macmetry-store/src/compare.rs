//! Two stretches of time side by side.

use crate::{Result, Store};
use macmetry_core::Metric;
use macmetry_core::timeline::{Happening, HappeningKind};
use rusqlite::params;
use serde::{Deserialize, Serialize};

/// What one stretch of time was like. A part nothing was recorded for is `None`, never zero.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct PeriodStats {
    pub from_ms: u64,
    pub to_ms: u64,
    /// How many minutes of it were recorded.
    pub minutes: u32,
    pub cpu_pct: Option<f64>,
    pub memory_pct: Option<f64>,
    /// Average power while recorded, of the whole Mac where that is known and of its parts otherwise.
    pub power_w: Option<f64>,
    pub drain_pct_per_hour: Option<f64>,
    pub crashes: u32,
    pub panics: u32,
}

impl PeriodStats {
    /// Counts the crash and panic reports that fall in this stretch.
    pub fn count_reports(&mut self, reports: &[Happening]) {
        let inside = |kind| {
            reports.iter().filter(|h| h.kind == kind && h.ts_ms >= self.from_ms && h.ts_ms < self.to_ms).count() as u32
        };
        (self.crashes, self.panics) = (inside(HappeningKind::Crash), inside(HappeningKind::Panic));
    }
}

impl Store {
    /// The averages between `from_ms` and `to_ms`, from the minute history.
    pub fn period_stats(&self, from_ms: u64, to_ms: u64) -> Result<PeriodStats> {
        let int = |v: u64| i64::try_from(v).unwrap_or(i64::MAX);
        let mut statement =
            self.conn.prepare("SELECT AVG(avg), COUNT(*) FROM minutes WHERE ts >= ?1 AND ts < ?2 AND metric = ?3")?;
        let mut average = |metric: Metric| {
            statement.query_row(params![int(from_ms), int(to_ms), metric.key()], |row| {
                Ok((row.get::<_, Option<f64>>(0)?, row.get::<_, u32>(1)?))
            })
        };
        let cpu = average(Metric::CpuTotal)?;
        let memory = average(Metric::MemoryUsedPct)?;
        let whole = average(Metric::PowerSystem)?;
        let parts = average(Metric::PowerParts)?;
        // The same choice the energy page makes: the whole Mac when it covers nearly as much time as the parts.
        let power = if whole.1 > 0 && whole.1 * 10 >= parts.1 * 9 { whole.0 } else { parts.0 };
        Ok(PeriodStats {
            from_ms,
            to_ms,
            minutes: cpu.1,
            cpu_pct: cpu.0,
            memory_pct: memory.0,
            power_w: power,
            drain_pct_per_hour: self.drain_between(from_ms, to_ms)?.screen_on_pct_per_hour,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_each_stretch_and_leaves_out_what_was_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        for (ts, cpu) in [(60_000i64, 10.0), (120_000, 30.0), (600_000, 80.0)] {
            store
                .conn
                .execute(
                    "INSERT INTO minutes (ts, metric, avg, min, max, n) VALUES (?1, ?2, ?3, ?3, ?3, 60)",
                    params![ts, Metric::CpuTotal.key(), cpu],
                )
                .unwrap();
        }
        let mut before = store.period_stats(0, 600_000).unwrap();
        assert_eq!((before.cpu_pct, before.minutes, before.power_w, before.memory_pct), (Some(20.0), 2, None, None));
        assert_eq!(store.period_stats(600_000, 700_000).unwrap().cpu_pct, Some(80.0));
        assert_eq!(store.period_stats(700_000, 800_000).unwrap().cpu_pct, None);
        before.count_reports(&[Happening::new(1, HappeningKind::Crash), Happening::new(600_000, HappeningKind::Panic)]);
        assert_eq!((before.crashes, before.panics), (1, 0));
    }
}
