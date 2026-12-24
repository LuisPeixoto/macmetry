//! What the recorded days say about what is coming.

use crate::{Result, Store};
use macmetry_core::Metric;
use macmetry_core::forecast::{Forecast, battery_worn, disk_full};

impl Store {
    pub fn forecasts(&self) -> Result<Vec<Forecast>> {
        let mut statement =
            self.conn.prepare("SELECT ts / 86400000, AVG(avg) FROM minutes WHERE metric = ?1 GROUP BY 1 ORDER BY 1")?;
        let free = statement
            .query_map([Metric::DiskFreePct.key()], |row| Ok((row.get::<_, u32>(0)?, row.get::<_, f64>(1)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let health: Vec<(u32, f64)> =
            self.battery_history()?.iter().filter_map(|d| Some((d.day, d.health_pct?))).collect();
        Ok(disk_full(&free).into_iter().chain(battery_worn(&health)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use macmetry_core::forecast::ForecastKind;
    use rusqlite::params;

    #[test]
    fn reads_the_free_space_of_each_day() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        assert!(store.forecasts().unwrap().is_empty());
        for day in 0..8i64 {
            store
                .conn
                .execute(
                    "INSERT INTO minutes (ts, metric, avg, min, max, n) VALUES (?1, ?2, ?3, 0, 0, 1)",
                    params![day * 86_400_000, Metric::DiskFreePct.key(), 40.0 - 2.0 * day as f64],
                )
                .unwrap();
        }
        let found = store.forecasts().unwrap();
        assert_eq!((found.len(), found[0].kind, found[0].days.round()), (1, ForecastKind::DiskFull, 13.0));
    }
}
