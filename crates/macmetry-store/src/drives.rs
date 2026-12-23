//! The health history: the last reading of each drive on each day, so wear and writing can be followed over years.

use crate::{DAY_MS, Result, Store};
use macmetry_core::health::{DriveDay, DriveHealth, HealthStatus};
use rusqlite::params;

/// How long daily health rows are kept.
pub const DRIVE_RETENTION_DAYS: u32 = 5 * 365;

pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS drive_days (
    drive TEXT NOT NULL, day INTEGER NOT NULL,
    written INTEGER, used INTEGER, spare INTEGER, errors INTEGER,
    PRIMARY KEY (drive, day)
) WITHOUT ROWID;";

impl Store {
    /// Keeps today's row of every drive that was read. A later reading of the same day replaces the earlier one.
    pub fn record_drives(&self, now_ms: u64, drives: &[DriveHealth]) -> Result<()> {
        let day = (now_ms / DAY_MS) as u32;
        let transaction = self.conn.unchecked_transaction()?;
        for drive in drives.iter().filter(|d| d.status == HealthStatus::Read) {
            transaction.execute(
                "INSERT OR REPLACE INTO drive_days (drive, day, written, used, spare, errors) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    drive.id,
                    day,
                    drive.written_bytes.map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
                    drive.percentage_used,
                    drive.spare_pct,
                    drive.media_errors.map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
                ],
            )?;
        }
        transaction.execute("DELETE FROM drive_days WHERE day < ?1", [day.saturating_sub(DRIVE_RETENTION_DAYS)])?;
        transaction.commit()?;
        Ok(())
    }

    /// The days kept for one drive, oldest first. A history made before this existed has none.
    pub fn drive_history(&self, id: &str) -> Result<Vec<DriveDay>> {
        let exists: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'drive_days')",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(Vec::new());
        }
        let mut statement = self
            .conn
            .prepare("SELECT day, written, used, spare, errors FROM drive_days WHERE drive = ?1 ORDER BY day")?;
        let rows = statement.query_map([id], |row| {
            let count = |i| row.get::<_, Option<i64>>(i).map(|v| v.map(|v| v.max(0) as u64));
            Ok(DriveDay {
                day: row.get(0)?,
                written_bytes: count(1)?,
                percentage_used: row.get(2)?,
                spare_pct: row.get(3)?,
                media_errors: count(4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(id: &str, written: u64, status: HealthStatus) -> DriveHealth {
        DriveHealth {
            id: id.into(),
            written_bytes: Some(written),
            percentage_used: Some(3),
            status,
            ..Default::default()
        }
    }

    fn open() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        (dir, store)
    }

    #[test]
    fn one_row_per_day_with_the_latest_reading() {
        let (_dir, store) = open();
        store.record_drives(DAY_MS * 100, &[drive("a", 10, HealthStatus::Read)]).unwrap();
        store.record_drives(DAY_MS * 100 + 5, &[drive("a", 20, HealthStatus::Read)]).unwrap();
        store.record_drives(DAY_MS * 101, &[drive("a", 30, HealthStatus::Read)]).unwrap();
        let days = store.drive_history("a").unwrap();
        assert_eq!(
            days.iter().map(|d| (d.day, d.written_bytes)).collect::<Vec<_>>(),
            [(100, Some(20)), (101, Some(30))]
        );
        assert_eq!(days[0].percentage_used, Some(3));
        assert_eq!(days[0].spare_pct, None, "not reported stays empty");
    }

    #[test]
    fn unread_drives_leave_no_row_and_old_rows_go() {
        let (_dir, store) = open();
        store
            .record_drives(DAY_MS, &[drive("a", 1, HealthStatus::Read), drive("u", 1, HealthStatus::Unsupported)])
            .unwrap();
        assert!(store.drive_history("u").unwrap().is_empty());
        let later = DAY_MS * u64::from(DRIVE_RETENTION_DAYS + 10);
        store.record_drives(later, &[drive("a", 2, HealthStatus::Read)]).unwrap();
        assert_eq!(store.drive_history("a").unwrap().len(), 1);
        store.clear().unwrap();
        assert!(store.drive_history("a").unwrap().is_empty());
    }

    #[test]
    fn an_older_history_without_the_table_reads_as_empty() {
        let (dir, store) = open();
        store.conn.execute("DROP TABLE drive_days", []).unwrap();
        drop(store);
        let store = Store::open_read_only(&dir.path().join("h.sqlite")).unwrap();
        assert!(store.drive_history("a").unwrap().is_empty());
    }
}
