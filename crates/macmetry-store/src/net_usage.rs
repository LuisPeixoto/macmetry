//! What each app moved over the network per day, in the person's own days. Only names and bytes are kept: never an
//! address, a site or a port.

use crate::{DAY_MS, Result, Store};
use macmetry_core::AppTraffic;
use macmetry_core::series::civil_from_days;
use rusqlite::params;
use serde::{Deserialize, Serialize};

/// Two whole months, so the current one is always complete.
pub const NETWORK_RETENTION_DAYS: u32 = 62;

pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS app_network (
    day INTEGER NOT NULL, app TEXT NOT NULL, is_app INTEGER NOT NULL,
    rx INTEGER NOT NULL, tx INTEGER NOT NULL,
    PRIMARY KEY (day, app, is_app)
) WITHOUT ROWID;";

/// What one app moved today and this month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AppNetwork {
    pub name: String,
    pub is_app: bool,
    pub today_rx: u64,
    pub today_tx: u64,
    pub month_rx: u64,
    pub month_tx: u64,
}

/// The network use of every app, heaviest this month first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NetworkUsage {
    /// The first day with anything recorded this month, as days since the Unix epoch. The month may have begun before.
    pub since_day: Option<u32>,
    /// The first day of this month.
    pub month_day: u32,
    pub apps: Vec<AppNetwork>,
}

/// The day of the month (1 to 31) of a day counted from the Unix epoch.
fn day_of_month(day: u32) -> u32 {
    civil_from_days(i64::from(day)).2
}

fn local_day(at_ms: u64, offset_ms: i64) -> u32 {
    let offset = offset_ms.clamp(-(DAY_MS as i64), DAY_MS as i64);
    u32::try_from(at_ms.saturating_add_signed(offset) / DAY_MS).unwrap_or(u32::MAX)
}

impl Store {
    /// Adds what each app moved to the day `at_ms` falls in. `offset_ms` moves the start of the day to the person's
    /// midnight.
    pub fn record_network(&self, at_ms: u64, offset_ms: i64, moved: &[AppTraffic]) -> Result<()> {
        let day = local_day(at_ms, offset_ms);
        let transaction = self.conn.unchecked_transaction()?;
        {
            let mut statement = transaction.prepare_cached(
                "INSERT INTO app_network (day, app, is_app, rx, tx) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (day, app, is_app) DO UPDATE SET rx = rx + excluded.rx, tx = tx + excluded.tx",
            )?;
            for app in moved.iter().filter(|a| a.rx_bytes + a.tx_bytes > 0) {
                let int = |v: u64| i64::try_from(v).unwrap_or(i64::MAX);
                statement.execute(params![day, app.name, app.is_app, int(app.rx_bytes), int(app.tx_bytes)])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// What each app moved today and this month. A history made before this existed has nothing.
    pub fn network_usage(&self, now_ms: u64, offset_ms: i64) -> Result<NetworkUsage> {
        let today = local_day(now_ms, offset_ms);
        let month_day = (today + 1).saturating_sub(day_of_month(today));
        let mut usage = NetworkUsage { month_day, ..Default::default() };
        if !self.has_table("app_network")? {
            return Ok(usage);
        }
        usage.since_day = self.conn.query_row(
            "SELECT MIN(day) FROM app_network WHERE day >= ?1 AND day <= ?2",
            [month_day, today],
            |row| row.get(0),
        )?;
        usage.apps = self
            .conn
            .prepare(
                "SELECT app, is_app, SUM(CASE WHEN day = ?2 THEN rx ELSE 0 END), SUM(CASE WHEN day = ?2 THEN tx ELSE 0 END),
                 SUM(rx), SUM(tx) FROM app_network WHERE day >= ?1 AND day <= ?2
                 GROUP BY app, is_app ORDER BY SUM(rx) + SUM(tx) DESC, app",
            )?
            .query_map([month_day, today], |row| {
                let bytes = |at| row.get::<_, i64>(at).map(|v| v.max(0) as u64);
                Ok(AppNetwork {
                    name: row.get(0)?,
                    is_app: row.get(1)?,
                    today_rx: bytes(2)?,
                    today_tx: bytes(3)?,
                    month_rx: bytes(4)?,
                    month_tx: bytes(5)?,
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(usage)
    }

    pub(crate) fn prune_network(&self, now_ms: u64) -> Result<()> {
        // One day more than kept, as the person's day may be behind this one.
        let oldest = local_day(now_ms, 0).saturating_sub(NETWORK_RETENTION_DAYS + 1);
        self.conn.execute("DELETE FROM app_network WHERE day < ?1", [oldest])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600_000;
    /// 1 January 2027, counted from the Unix epoch.
    const NEW_YEAR: u64 = 20_819;

    fn open() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        (dir, store)
    }

    fn app(name: &str, rx: u64, tx: u64) -> AppTraffic {
        AppTraffic { name: name.into(), is_app: true, rx_bytes: rx, tx_bytes: tx, connections: 1 }
    }

    #[test]
    fn knows_the_day_of_the_month() {
        assert_eq!(day_of_month(0), 1);
        assert_eq!(day_of_month(NEW_YEAR as u32), 1);
        assert_eq!(day_of_month(NEW_YEAR as u32 - 1), 31);
        // 29 February 2024 and the day after.
        assert_eq!((day_of_month(19_782), day_of_month(19_783)), (29, 1));
        // 2100 is not a leap year: 28 February, then 1 March.
        assert_eq!((day_of_month(47_540), day_of_month(47_541)), (28, 1));
    }

    #[test]
    fn a_day_and_a_month_end_at_the_persons_midnight() {
        let (_dir, store) = open();
        let midnight = NEW_YEAR * DAY_MS;
        let offset = -3 * HOUR;
        // One in the morning in Greenwich is still last year three hours to the west.
        store.record_network(midnight + HOUR as u64, offset, &[app("Mail", 100, 10)]).unwrap();
        store.record_network(midnight + 4 * HOUR as u64, offset, &[app("Mail", 5, 1)]).unwrap();
        let usage = store.network_usage(midnight + 5 * HOUR as u64, offset).unwrap();
        assert_eq!((usage.apps[0].today_rx, usage.apps[0].month_rx), (5, 5));
        assert_eq!((usage.since_day, usage.month_day), (Some(NEW_YEAR as u32), NEW_YEAR as u32));
        let before = store.network_usage(midnight + HOUR as u64, offset).unwrap();
        assert_eq!((before.apps[0].today_rx, before.month_day), (100, NEW_YEAR as u32 - 31));
    }

    #[test]
    fn adds_up_the_month_and_sorts_by_it() {
        let (_dir, store) = open();
        let day = |n: u64| (NEW_YEAR + n) * DAY_MS;
        store.record_network(day(3), 0, &[app("Mail", 100, 10), app("Quiet", 0, 0)]).unwrap();
        store.record_network(day(3) + 9, 0, &[app("Mail", 1, 1)]).unwrap();
        store.record_network(day(4), 0, &[app("Mail", 7, 0), app("Chat", 900, 0)]).unwrap();
        let usage = store.network_usage(day(4) + 1, 0).unwrap();
        assert_eq!(usage.apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Chat", "Mail"]);
        let mail = &usage.apps[1];
        assert_eq!((mail.today_rx, mail.today_tx, mail.month_rx, mail.month_tx), (7, 0, 108, 11));
        assert_eq!(usage.since_day, Some(NEW_YEAR as u32 + 3), "the month began before the record did");
    }

    #[test]
    fn ages_out_and_is_forgotten_with_the_apps() {
        let (_dir, store) = open();
        store.record_network(NEW_YEAR * DAY_MS, 0, &[app("Mail", 1, 1)]).unwrap();
        store.maintain((NEW_YEAR + 31) * DAY_MS).unwrap();
        assert_eq!(store.network_usage(NEW_YEAR * DAY_MS, 0).unwrap().apps.len(), 1);
        store.maintain((NEW_YEAR + 64) * DAY_MS).unwrap();
        assert!(store.network_usage(NEW_YEAR * DAY_MS, 0).unwrap().apps.is_empty());
        for forget in [Store::clear_apps, Store::clear] {
            store.record_network(NEW_YEAR * DAY_MS, 0, &[app("Mail", 1, 1)]).unwrap();
            forget(&store).unwrap();
            assert!(store.network_usage(NEW_YEAR * DAY_MS, 0).unwrap().apps.is_empty());
        }
    }

    #[test]
    fn an_older_history_opened_read_only_has_nothing() {
        let (dir, store) = open();
        store.conn.execute_batch("DROP TABLE app_network;").unwrap();
        drop(store);
        let store = Store::open_read_only(&dir.path().join("h.sqlite")).unwrap();
        assert!(store.network_usage(NEW_YEAR * DAY_MS, 0).unwrap().apps.is_empty());
    }
}
