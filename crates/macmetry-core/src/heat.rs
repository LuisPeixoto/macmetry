//! How busy each core was, minute by minute, for the last hour. It lives in memory only.

use serde::Serialize;
use std::collections::VecDeque;

const MINUTE_MS: u64 = 60_000;
/// How many minutes are kept.
pub const HEAT_MINUTES: usize = 60;

/// The average use of every core over one minute, in percent.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HeatColumn {
    pub minute_ms: u64,
    pub usage: Vec<f64>,
}

#[derive(Debug, Default)]
pub struct CoreHeat {
    columns: VecDeque<(HeatColumn, u32)>,
}

impl CoreHeat {
    /// Adds one reading. A reading older than the newest minute (the clock was set back) starts the record again.
    pub fn push(&mut self, ts_ms: u64, usage: impl ExactSizeIterator<Item = f64>) {
        let minute_ms = ts_ms / MINUTE_MS * MINUTE_MS;
        if let Some((column, n)) = self.columns.back_mut() {
            if column.minute_ms == minute_ms && column.usage.len() == usage.len() {
                *n += 1;
                for (mean, value) in column.usage.iter_mut().zip(usage) {
                    *mean += (value - *mean) / f64::from(*n);
                }
                return;
            }
            if minute_ms < column.minute_ms {
                self.columns.clear();
            }
        }
        self.columns.push_back((HeatColumn { minute_ms, usage: usage.collect() }, 1));
        while self.columns.front().is_some_and(|(c, _)| c.minute_ms + HEAT_MINUTES as u64 * MINUTE_MS <= minute_ms) {
            self.columns.pop_front();
        }
    }

    /// The recorded minutes, oldest first. Minutes without a reading are absent.
    pub fn columns(&self) -> Vec<HeatColumn> {
        self.columns.iter().map(|(c, _)| c.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push(heat: &mut CoreHeat, ts: u64, usage: [f64; 2]) {
        heat.push(ts, usage.into_iter());
    }

    #[test]
    fn readings_of_a_minute_are_averaged() {
        let mut heat = CoreHeat::default();
        push(&mut heat, 120_000, [10.0, 0.0]);
        push(&mut heat, 150_000, [30.0, 50.0]);
        push(&mut heat, 180_000, [1.0, 2.0]);
        assert_eq!(
            heat.columns(),
            [
                HeatColumn { minute_ms: 120_000, usage: vec![20.0, 25.0] },
                HeatColumn { minute_ms: 180_000, usage: vec![1.0, 2.0] },
            ]
        );
    }

    #[test]
    fn only_the_last_hour_is_kept_and_a_clock_set_back_starts_again() {
        let mut heat = CoreHeat::default();
        for minute in 0..=70 {
            push(&mut heat, minute * MINUTE_MS, [1.0, 1.0]);
        }
        assert_eq!(heat.columns().len(), HEAT_MINUTES);
        assert_eq!(heat.columns()[0].minute_ms, 11 * MINUTE_MS);
        push(&mut heat, 100 * MINUTE_MS + MINUTE_MS * 60, [1.0, 1.0]);
        assert_eq!(heat.columns().len(), 1, "after a long sleep nothing older than an hour stays");
        push(&mut heat, MINUTE_MS, [1.0, 1.0]);
        assert_eq!(heat.columns().len(), 1);
        assert_eq!(heat.columns()[0].minute_ms, MINUTE_MS);
    }
}
