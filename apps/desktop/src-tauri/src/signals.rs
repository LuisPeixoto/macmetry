//! Once a minute, works out what the alert rules watch that is not read from the Mac: how it differs from its usual,
//! which app keeps growing and what keeps it awake on battery. Only what an enabled rule asks for is worked out.

use macmetry_core::alerts::Rule;
use macmetry_core::model::Signals;
use macmetry_core::{AppGroup, AwakeKind, FindingCode, Metric, Snapshot};
use macmetry_store::{Store, diagnose_now};
use macmetry_sys::awake;
use macmetry_sys::system::utc_offset_ms;

/// How far back an app's memory is looked at to say that it keeps growing.
const GROWTH_RANGE_MS: u64 = 6 * 3_600_000;

fn watched(rules: &[Rule], metric: Metric) -> bool {
    rules.iter().any(|r| r.enabled && r.metric == metric)
}

pub fn work_out(rules: &[Rule], store: Option<&Store>, snapshot: &Snapshot, apps: &[AppGroup]) -> Signals {
    let mut signals = Signals::default();
    let now = snapshot.timestamp_ms;
    if watched(rules, Metric::AppsAwakeOnBattery)
        && snapshot.battery.as_ref().is_some_and(|b| !b.on_ac_power)
        && let Ok(holders) = awake::read()
    {
        // Only apps: macOS's own services hold the Mac awake as a matter of course.
        let mut holding = holders.into_iter().filter(|h| h.is_app && h.kinds.contains(&AwakeKind::System));
        let first = holding.next();
        signals.awake_on_battery = Some(u32::from(first.is_some()) + holding.count() as u32);
        signals.awake_app = first.map(|h| h.app);
    } else if watched(rules, Metric::AppsAwakeOnBattery) && snapshot.battery.is_some() {
        signals.awake_on_battery = Some(0);
    }
    let Some(store) = store else { return signals };
    if watched(rules, Metric::TempAboveUsual)
        && let Some(hottest) = Metric::TempMax.value(snapshot)
        && let Ok(usual) = store.normals(&[Metric::TempMax], now, utc_offset_ms())
    {
        signals.temp_above_usual_c = usual.get(&Metric::TempMax).map(|n| hottest - n.median);
    }
    if watched(rules, Metric::AppsUnusual)
        && !apps.is_empty()
        && let Ok(diagnosis) = diagnose_now(Some(store), snapshot.clone(), apps, utc_offset_ms())
    {
        let unusual: Vec<_> = diagnosis
            .findings
            .into_iter()
            .filter(|f| matches!(f.code, FindingCode::AppMemoryUnusual | FindingCode::AppCpuUnusual))
            .collect();
        signals.unusual_apps = Some(unusual.len() as u32);
        signals.unusual_app = unusual.into_iter().find_map(|f| f.app);
    }
    if watched(rules, Metric::AppsMemoryGrowth)
        && let Ok(growing) = store.growing_apps(now.saturating_sub(GROWTH_RANGE_MS), now)
    {
        let first = growing.into_iter().next();
        signals.memory_growth_bytes = Some(first.as_ref().map_or(0, |g| g.growth_bytes));
        signals.growing_app = first.map(|g| g.name);
    }
    signals
}
