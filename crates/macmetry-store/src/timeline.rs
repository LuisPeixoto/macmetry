//! Everything the history knows happened between two times: what was recorded as it happened, the times the Mac
//! slept, and the processor spikes, which are found in the minute averages when asked.

use crate::{AppMeasure, Result, Store};
use macmetry_core::Metric;
use macmetry_core::timeline::{Happening, HappeningKind, spikes};
use rusqlite::params;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

const HOUR_MS: u64 = 3_600_000;

impl Store {
    /// Oldest first. Crashes and panics are not here: they are macOS's own reports, read where they are asked for.
    pub fn timeline(&self, from_ms: u64, to_ms: u64, offset_ms: i64) -> Result<Vec<Happening>> {
        let mut found = self.events(from_ms, to_ms)?;
        found.extend(self.sleeps(from_ms)?.into_iter().filter(|s| s.end_ms <= to_ms).map(|s| Happening {
            value: Some((s.asleep_ms / 1000) as f64),
            ..Happening::new(s.end_ms, HappeningKind::Sleep)
        }));
        found.extend(self.spikes(from_ms, to_ms, offset_ms)?);
        found.sort_by_key(|h| h.ts_ms);
        Ok(found)
    }

    /// The processor spikes between two times, each with the app that used it most then, when apps were recorded.
    pub fn spikes(&self, from_ms: u64, to_ms: u64, offset_ms: i64) -> Result<Vec<Happening>> {
        let int = |v: u64| i64::try_from(v).unwrap_or(i64::MAX);
        let mut statement = self
            .conn
            .prepare("SELECT ts, avg, max FROM minutes WHERE ts BETWEEN ?1 AND ?2 AND metric = ?3 ORDER BY ts")?;
        let minutes = statement
            .query_map(params![int(from_ms), int(to_ms), Metric::CpuTotal.key()], |row| {
                Ok((row.get::<_, i64>(0)?.max(0) as u64, row.get::<_, f64>(1)?, row.get::<_, f64>(2)?))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        // What is usual at each hour of the day, worked out once for each hour that had a busy minute.
        let mut usual: HashMap<u64, Option<f64>> = HashMap::new();
        let mut failed = None;
        let found = spikes(&minutes, |ts| {
            let hour = ts.saturating_add_signed(offset_ms) / HOUR_MS % 24;
            match usual.entry(hour) {
                Entry::Occupied(known) => *known.get(),
                Entry::Vacant(new) => *new.insert(match self.normals(&[Metric::CpuTotal], ts, offset_ms) {
                    Ok(found) => found.get(&Metric::CpuTotal).map(|n| n.high),
                    Err(e) => {
                        failed = Some(e);
                        None
                    }
                }),
            }
        });
        if let Some(e) = failed {
            return Err(e);
        }
        found
            .into_iter()
            .map(|(ts, peak)| {
                let app = self.apps_at(ts, AppMeasure::Cpu, 1)?.into_iter().next().map(|a| a.name);
                Ok(Happening { app, value: Some(peak), ..Happening::new(ts, HappeningKind::Spike) })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use macmetry_core::Snapshot;
    use macmetry_core::drain::Sleep;

    #[test]
    fn puts_events_sleeps_and_spikes_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        for (minute, cpu) in [(1u64, 10.0), (2, 90.0), (3, 10.0)] {
            store
                .conn
                .execute(
                    "INSERT INTO minutes (ts, metric, avg, min, max, n) VALUES (?1, ?2, ?3, ?3, ?3, 60)",
                    params![(minute * 60_000) as i64, Metric::CpuTotal.key(), cpu],
                )
                .unwrap();
        }
        store.record_event(&Happening::new(150_000, HappeningKind::ChargerIn)).unwrap();
        let sleep = Sleep { start_ms: 1, end_ms: 90_000, asleep_ms: 60_000, ..Default::default() };
        store.record(&Snapshot { timestamp_ms: 90_000, sleep: Some(sleep), ..Default::default() }).unwrap();
        let found = store.timeline(0, 600_000, 0).unwrap();
        assert_eq!(
            found.iter().map(|h| (h.ts_ms, h.kind)).collect::<Vec<_>>(),
            [(90_000, HappeningKind::Sleep), (120_000, HappeningKind::Spike), (150_000, HappeningKind::ChargerIn)]
        );
        assert_eq!((found[0].value, found[1].value), (Some(60.0), Some(90.0)));
    }
}
