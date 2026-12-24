//! The things that happened, kept as long as the minute history.

use crate::{MINUTE_RETENTION_MS, Result, Store};
use macmetry_core::timeline::{Happening, HappeningKind};
use rusqlite::params;

pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS events (
    ts INTEGER NOT NULL, kind TEXT NOT NULL, subject TEXT NOT NULL,
    app TEXT, value REAL,
    PRIMARY KEY (ts, kind, subject)
) WITHOUT ROWID;";

/// A boot time that moved less than this is the clock being corrected, not a restart.
const BOOT_SLACK_MS: u64 = 120_000;

fn int(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

impl Store {
    pub fn record_event(&self, event: &Happening) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO events (ts, kind, subject, app, value) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                int(event.ts_ms),
                event.kind.key(),
                event.subject.as_deref().unwrap_or_default(),
                event.app,
                event.value
            ],
        )?;
        Ok(())
    }

    /// What was recorded between two times, oldest first. A history made before this existed has nothing.
    pub fn events(&self, from_ms: u64, to_ms: u64) -> Result<Vec<Happening>> {
        if !self.has_table("events")? {
            return Ok(Vec::new());
        }
        let mut statement = self.conn.prepare(
            "SELECT ts, kind, subject, app, value FROM events WHERE ts >= ?1 AND ts <= ?2 ORDER BY ts, kind",
        )?;
        let mut rows = statement.query(params![int(from_ms), int(to_ms)])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            // A kind written by a newer version is left out.
            let Some(kind) = HappeningKind::from_key(&row.get::<_, String>(1)?) else { continue };
            let subject: String = row.get(2)?;
            found.push(Happening {
                ts_ms: row.get::<_, i64>(0)?.max(0) as u64,
                kind,
                subject: Some(subject).filter(|s| !s.is_empty()),
                app: row.get(3)?,
                value: row.get(4)?,
            });
        }
        Ok(found)
    }

    /// Takes the time this Mac started, and records a restart when it started after everything recorded so far. A
    /// clock that was set also moves the boot time, but then there are readings from after it.
    pub fn note_boot(&self, boot_ms: u64) -> Result<()> {
        if boot_ms == 0 {
            return Ok(());
        }
        let before = self.meta("boot_time")?.map(|v| v.max(0) as u64);
        let newest: Option<i64> = self.conn.query_row(
            "SELECT MAX(t) FROM (SELECT MAX(ts) AS t FROM raw UNION ALL SELECT MAX(ts) FROM minutes)",
            [],
            |row| row.get(0),
        )?;
        if before.is_some_and(|before| boot_ms > before + BOOT_SLACK_MS)
            && newest.is_none_or(|t| boot_ms > t.max(0) as u64)
        {
            self.record_event(&Happening::new(boot_ms, HappeningKind::Restart))?;
        }
        self.set_meta("boot_time", int(boot_ms))
    }

    pub(crate) fn prune_events(&self, now_ms: u64) -> Result<()> {
        self.conn.execute("DELETE FROM events WHERE ts < ?1", [int(now_ms.saturating_sub(MINUTE_RETENTION_MS))])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use macmetry_core::Snapshot;

    const HOUR: u64 = 3_600_000;

    fn open() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        (dir, store)
    }

    fn restarts(store: &Store) -> Vec<u64> {
        store.events(0, u64::MAX).unwrap().iter().map(|h| h.ts_ms).collect()
    }

    #[test]
    fn a_restart_is_a_boot_after_the_last_reading() {
        let (_dir, store) = open();
        store.note_boot(HOUR).unwrap();
        store.record(&Snapshot { timestamp_ms: 10 * HOUR, ..Default::default() }).unwrap();
        store.note_boot(HOUR + 1_000).unwrap();
        store.note_boot(5 * HOUR).unwrap();
        assert!(restarts(&store).is_empty(), "a clock set forward is not a restart");
        store.note_boot(11 * HOUR).unwrap();
        store.note_boot(11 * HOUR).unwrap();
        assert_eq!(restarts(&store), [11 * HOUR]);
    }

    #[test]
    fn events_keep_what_they_said_and_age_out() {
        let (_dir, store) = open();
        let event = Happening {
            subject: Some("cpu_high".into()),
            app: Some("Docker".into()),
            value: Some(95.0),
            ..Happening::new(HOUR, HappeningKind::AlertFired)
        };
        store.record_event(&event).unwrap();
        assert_eq!(store.events(0, 2 * HOUR).unwrap(), [event]);
        assert!(store.events(2 * HOUR, 3 * HOUR).unwrap().is_empty());
        store.maintain(MINUTE_RETENTION_MS + 2 * HOUR).unwrap();
        assert!(store.events(0, u64::MAX).unwrap().is_empty());
    }
}
