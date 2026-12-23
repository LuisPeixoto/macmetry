//! How fast the battery goes down, from what was recorded: with the screen on and while the Mac slept, and since when
//! it has been off the charger. Nothing is said until there is enough to go on.

use serde::{Deserialize, Serialize};

/// The time with the screen on, or asleep, that is needed before a rate means anything: a battery reports whole
/// percent, so a few minutes say nothing.
const ENOUGH_AWAKE_MS: u64 = 30 * 60_000;
const ENOUGH_ASLEEP_MS: u64 = 60 * 60_000;
/// A rise of more than this is a charge, not the battery's gauge settling.
const CHARGE_STEP: f64 = 1.0;
const MINUTE_MS: u64 = 60_000;

/// One stretch of sleep, with the battery on either side of it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Sleep {
    pub start_ms: u64,
    pub end_ms: u64,
    pub asleep_ms: u64,
    pub percent_before: Option<f64>,
    pub percent_after: Option<f64>,
    pub on_ac_before: bool,
    pub on_ac_after: bool,
}

impl Sleep {
    /// The percent the battery lost asleep, when the charger played no part in it.
    fn lost(&self) -> Option<f64> {
        if self.on_ac_before || self.on_ac_after {
            return None;
        }
        let lost = self.percent_before? - self.percent_after?;
        // It was plugged in and out while asleep.
        (lost >= -CHARGE_STEP).then_some(lost)
    }

    fn charged(&self) -> bool {
        self.on_ac_after
            || self.percent_before.zip(self.percent_after).is_some_and(|(before, after)| after - before > CHARGE_STEP)
    }
}

/// The battery over one recorded minute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatteryMinute {
    pub ts_ms: u64,
    pub percent: f64,
    /// The share of the minute on the charger, and with the screen on.
    pub on_ac: f64,
    pub screen_on: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Drain {
    pub screen_on_pct_per_hour: Option<f64>,
    pub asleep_pct_per_hour: Option<f64>,
    /// When the charger was last seen; `None` while on it, and when it was never recorded.
    pub on_battery_since_ms: Option<u64>,
}

fn per_hour(lost: f64, ms: u64, enough: u64) -> Option<f64> {
    (ms >= enough).then(|| lost.max(0.0) / (ms as f64 / 3_600_000.0))
}

/// `minutes` and `sleeps` in the order they happened.
pub fn drain(minutes: &[BatteryMinute], sleeps: &[Sleep]) -> Drain {
    let (mut awake_lost, mut awake_ms) = (0.0, 0);
    let mut charger_seen = None;
    for (i, now) in minutes.iter().enumerate() {
        if now.on_ac > 0.0 {
            charger_seen = Some(now.ts_ms + MINUTE_MS);
        }
        let Some(before) = i.checked_sub(1).map(|i| &minutes[i]) else { continue };
        // A charge while nothing was recorded still counts as one.
        if now.percent - before.percent > CHARGE_STEP {
            charger_seen = charger_seen.max(Some(now.ts_ms));
        }
        let on_screen = |m: &BatteryMinute| m.on_ac == 0.0 && m.screen_on.is_some_and(|s| s >= 0.99);
        if now.ts_ms.saturating_sub(before.ts_ms) == MINUTE_MS && on_screen(before) && on_screen(now) {
            awake_lost += before.percent - now.percent;
            awake_ms += MINUTE_MS;
        }
    }

    let (mut asleep_lost, mut asleep_ms) = (0.0, 0u64);
    for sleep in sleeps {
        if sleep.charged() {
            charger_seen = charger_seen.max(Some(sleep.end_ms));
        }
        if let Some(lost) = sleep.lost() {
            asleep_lost += lost;
            asleep_ms = asleep_ms.saturating_add(sleep.asleep_ms);
        }
    }

    let on_charger = minutes.last().is_some_and(|m| m.on_ac > 0.0);
    Drain {
        screen_on_pct_per_hour: per_hour(awake_lost, awake_ms, ENOUGH_AWAKE_MS),
        asleep_pct_per_hour: per_hour(asleep_lost, asleep_ms, ENOUGH_ASLEEP_MS),
        on_battery_since_ms: charger_seen.filter(|_| !on_charger),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minute(n: u64, percent: f64, on_ac: f64, screen: f64) -> BatteryMinute {
        BatteryMinute { ts_ms: n * MINUTE_MS, percent, on_ac, screen_on: Some(screen) }
    }

    fn sleep(hours: u64, before: f64, after: f64) -> Sleep {
        Sleep {
            start_ms: 0,
            end_ms: hours * 3_600_000,
            asleep_ms: hours * 3_600_000,
            percent_before: Some(before),
            percent_after: Some(after),
            ..Default::default()
        }
    }

    #[test]
    fn a_percent_a_minute_with_the_screen_on_is_sixty_an_hour() {
        let minutes: Vec<_> = (0..=30).map(|n| minute(n, 90.0 - n as f64, 0.0, 1.0)).collect();
        assert_eq!(drain(&minutes, &[]).screen_on_pct_per_hour, Some(60.0));
        assert_eq!(drain(&minutes[..20], &[]).screen_on_pct_per_hour, None, "too little to say");
    }

    #[test]
    fn the_charger_the_dark_screen_and_the_gaps_do_not_count() {
        let mut minutes: Vec<_> = (0..=30).map(|n| minute(n, 90.0, 0.0, 1.0)).collect();
        minutes.push(minute(31, 40.0, 0.0, 0.0)); // screen off
        minutes.push(minute(200, 20.0, 0.0, 1.0)); // after a gap
        minutes.push(minute(201, 80.0, 1.0, 1.0)); // plugged in
        let out = drain(&minutes, &[]);
        assert_eq!(out.screen_on_pct_per_hour, Some(0.0));
        assert_eq!(out.on_battery_since_ms, None, "on the charger now");
    }

    #[test]
    fn sleep_is_measured_by_what_it_cost_and_a_charge_spoils_it() {
        let out = drain(&[], &[sleep(2, 80.0, 78.0), sleep(3, 50.0, 90.0)]);
        assert_eq!(out.asleep_pct_per_hour, Some(1.0), "the night it was plugged in is left out");
        let mut plugged = sleep(2, 80.0, 79.0);
        plugged.on_ac_before = true;
        assert_eq!(drain(&[], &[plugged]).asleep_pct_per_hour, None);
        let unknown = Sleep { asleep_ms: 7_200_000, ..Default::default() };
        assert_eq!(drain(&[], &[unknown]).asleep_pct_per_hour, None, "a Mac without the reading");
    }

    #[test]
    fn says_since_when_it_is_off_the_charger() {
        let minutes = [minute(0, 100.0, 1.0, 1.0), minute(1, 100.0, 0.5, 1.0), minute(2, 99.0, 0.0, 1.0)];
        assert_eq!(drain(&minutes, &[]).on_battery_since_ms, Some(2 * MINUTE_MS));
        let unseen = [minute(10, 50.0, 0.0, 1.0), minute(90, 70.0, 0.0, 1.0)];
        assert_eq!(drain(&unseen, &[]).on_battery_since_ms, Some(90 * MINUTE_MS), "charged while nothing recorded");
        assert_eq!(drain(&unseen[..1], &[]).on_battery_since_ms, None, "never seen on the charger");
    }
}
