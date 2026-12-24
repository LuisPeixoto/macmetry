//! Things that happen to a Mac, for the timeline: what is recorded, and the detector that notices changes between
//! readings.

use crate::model::{Snapshot, ThermalPressure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HappeningKind {
    Restart,
    /// The value is how long the Mac slept, in seconds.
    Sleep,
    ThermalStart,
    ThermalEnd,
    ChargerIn,
    ChargerOut,
    AlertFired,
    AlertResolved,
    Crash,
    Panic,
    /// The value is the percent the CPU reached.
    Spike,
}

impl HappeningKind {
    pub const ALL: [Self; 11] = [
        Self::Restart,
        Self::Sleep,
        Self::ThermalStart,
        Self::ThermalEnd,
        Self::ChargerIn,
        Self::ChargerOut,
        Self::AlertFired,
        Self::AlertResolved,
        Self::Crash,
        Self::Panic,
        Self::Spike,
    ];

    /// The stable name it is stored and printed under.
    pub fn key(self) -> &'static str {
        match self {
            Self::Restart => "restart",
            Self::Sleep => "sleep",
            Self::ThermalStart => "thermal_start",
            Self::ThermalEnd => "thermal_end",
            Self::ChargerIn => "charger_in",
            Self::ChargerOut => "charger_out",
            Self::AlertFired => "alert_fired",
            Self::AlertResolved => "alert_resolved",
            Self::Crash => "crash",
            Self::Panic => "panic",
            Self::Spike => "spike",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }
}

/// One thing that happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Happening {
    pub ts_ms: u64,
    pub kind: HappeningKind,
    /// What it is about: a rule's id for an alert.
    pub subject: Option<String>,
    /// The app behind it, when there is one to name.
    pub app: Option<String>,
    pub value: Option<f64>,
}

impl Happening {
    pub fn new(ts_ms: u64, kind: HappeningKind) -> Self {
        Self { ts_ms, kind, subject: None, app: None, value: None }
    }
}

/// The processor use a minute must average to be part of a spike, whatever is usual.
const SPIKE_FLOOR: f64 = 70.0;
/// Busy minutes closer together than this are one spike.
const SPIKE_GAP_MS: u64 = 5 * 60_000;

/// The spikes in `(timestamp_ms, average, peak)` minutes given oldest first, as the time and value of each one's peak.
/// `usual_high` says what nine minutes in ten stay under at that time, when that is known: a Mac that is always that
/// busy then is not spiking.
pub fn spikes(minutes: &[(u64, f64, f64)], mut usual_high: impl FnMut(u64) -> Option<f64>) -> Vec<(u64, f64)> {
    let mut found: Vec<(u64, f64)> = Vec::new();
    let mut last_busy = None;
    for &(ts, average, peak) in minutes {
        if average < SPIKE_FLOOR || usual_high(ts).is_some_and(|high| average <= high) {
            continue;
        }
        match (found.last_mut(), last_busy) {
            (Some(spike), Some(before)) if ts.saturating_sub(before) <= SPIKE_GAP_MS => {
                if peak > spike.1 {
                    *spike = (ts, peak);
                }
            }
            _ => found.push((ts, peak)),
        }
        last_busy = Some(ts);
    }
    found
}

/// Heat must stay away this long before the slowing is called over, so it does not flap.
const COOL_MS: u64 = 60_000;

/// Notices the charger being plugged or unplugged and the Mac slowing down with heat.
#[derive(Debug, Default)]
pub struct Watcher {
    on_ac: Option<bool>,
    hot: bool,
    cool_since: Option<u64>,
}

impl Watcher {
    pub fn observe(&mut self, snapshot: &Snapshot) -> Vec<Happening> {
        let at = snapshot.timestamp_ms;
        let mut found = Vec::new();
        if let Some(battery) = &snapshot.battery {
            if self.on_ac.is_some_and(|before| before != battery.on_ac_power) {
                let kind = if battery.on_ac_power { HappeningKind::ChargerIn } else { HappeningKind::ChargerOut };
                let value = battery.adapter_w.filter(|_| battery.on_ac_power);
                found.push(Happening { value, ..Happening::new(at, kind) });
            }
            self.on_ac = Some(battery.on_ac_power);
        }
        if let Some(pressure) = snapshot.thermal_pressure {
            if pressure >= ThermalPressure::Heavy {
                if !self.hot {
                    found.push(Happening::new(at, HappeningKind::ThermalStart));
                }
                (self.hot, self.cool_since) = (true, None);
            } else if self.hot {
                let since = *self.cool_since.get_or_insert(at);
                if at.saturating_sub(since) >= COOL_MS {
                    found.push(Happening::new(since, HappeningKind::ThermalEnd));
                    (self.hot, self.cool_since) = (false, None);
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Battery;

    fn snapshot(at: u64, on_ac: bool, pressure: ThermalPressure) -> Snapshot {
        Snapshot {
            timestamp_ms: at,
            thermal_pressure: Some(pressure),
            battery: Some(Battery { on_ac_power: on_ac, ..Default::default() }),
            ..Default::default()
        }
    }

    #[test]
    fn only_changes_happen_and_heat_does_not_flap() {
        use ThermalPressure::{Heavy, Nominal};
        let mut watcher = Watcher::default();
        let mut kinds = |at, on_ac, pressure| {
            watcher.observe(&snapshot(at, on_ac, pressure)).into_iter().map(|h| (h.ts_ms, h.kind)).collect::<Vec<_>>()
        };
        assert!(kinds(0, true, Nominal).is_empty(), "the first reading is not a change");
        assert_eq!(kinds(1, false, Nominal), [(1, HappeningKind::ChargerOut)]);
        assert_eq!(kinds(2, false, Heavy), [(2, HappeningKind::ThermalStart)]);
        assert!(kinds(10_000, false, Nominal).is_empty());
        assert!(kinds(20_000, false, Heavy).is_empty(), "back before it was over");
        assert!(kinds(30_000, false, Nominal).is_empty());
        assert_eq!(kinds(90_000, false, Nominal), [(30_000, HappeningKind::ThermalEnd)]);
    }

    #[test]
    fn busy_minutes_close_together_are_one_spike_at_its_peak() {
        let minute = 60_000;
        let minutes: Vec<(u64, f64, f64)> =
            [(1, 75.0, 80.0), (2, 90.0, 99.0), (3, 20.0, 30.0), (4, 80.0, 85.0), (30, 72.0, 73.0), (31, 69.0, 100.0)]
                .map(|(m, a, p)| (m * minute, a, p))
                .to_vec();
        assert_eq!(spikes(&minutes, |_| None), [(2 * minute, 99.0), (30 * minute, 73.0)]);
        assert_eq!(spikes(&minutes, |_| Some(85.0)), [(2 * minute, 99.0)], "usual business is not a spike");
    }

    #[test]
    fn every_kind_has_a_key_that_reads_back() {
        for kind in HappeningKind::ALL {
            assert_eq!(HappeningKind::from_key(kind.key()), Some(kind));
            assert_eq!(serde_json::to_value(kind).unwrap(), kind.key());
        }
    }
}
