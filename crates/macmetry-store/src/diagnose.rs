//! Gathers what a diagnosis needs from the history.

use crate::{Result, Store};
use macmetry_core::diagnosis::{Context, Diagnosis, diagnose};
use macmetry_core::{AppGroup, Metric, Snapshot};

/// CPU is judged over this long, so a passing spike is not the answer.
const RECENT_MS: u64 = 5 * 60_000;
/// Only the heaviest apps by each measure are compared with their own usual.
const COMPARED: usize = 10;
const NORMALS: [Metric; 4] = [Metric::CpuTotal, Metric::MemoryUsedPct, Metric::SwapUsed, Metric::TempMax];

/// Why the Mac may be slow now. Without a history it still answers, with nothing to compare against.
pub fn diagnose_now(store: Option<&Store>, snapshot: Snapshot, apps: &[AppGroup], offset_ms: i64) -> Result<Diagnosis> {
    let mut context = Context { snapshot, apps, ..Default::default() };
    if let Some(store) = store {
        let now = context.snapshot.timestamp_ms;
        let series = store.query(Metric::CpuTotal, now.saturating_sub(RECENT_MS), now, 1)?;
        let points = &series.points;
        context.cpu_recent =
            (!points.is_empty()).then(|| points.iter().map(|p| p.avg).sum::<f64>() / points.len() as f64);
        for metric in NORMALS {
            if let Some(normal) = store.normal(metric, now, offset_ms)? {
                context.normals.insert(metric, normal);
            }
        }
        let mut heaviest: Vec<&AppGroup> = apps.iter().collect();
        heaviest.sort_by(|a, b| b.cpu_pct.total_cmp(&a.cpu_pct));
        let mut names: Vec<&str> = heaviest.iter().take(COMPARED).map(|a| a.name.as_str()).collect();
        heaviest.sort_by_key(|a| std::cmp::Reverse(a.memory_bytes));
        names.extend(heaviest.iter().take(COMPARED).map(|a| a.name.as_str()));
        for name in names {
            context.app_normals.insert(name.to_string(), store.app_normal(name, now, offset_ms)?);
        }
    }
    Ok(diagnose(&context))
}

#[cfg(test)]
mod tests {
    use super::*;
    use macmetry_core::model::CpuUsage;

    #[test]
    fn the_recorded_minutes_decide_how_busy_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("h.sqlite")).unwrap();
        let cpu = |at, total_pct| Snapshot {
            timestamp_ms: at,
            cpu: Some(CpuUsage { total_pct, ..Default::default() }),
            ..Default::default()
        };
        for second in 0..100u64 {
            store.record(&cpu(1_000_000 + second * 1_000, 10.0)).unwrap();
        }
        let spike = cpu(1_100_000, 100.0);
        assert!(diagnose_now(Some(&store), spike.clone(), &[], 0).unwrap().findings.is_empty());
        assert_eq!(diagnose_now(None, spike, &[], 0).unwrap().findings.len(), 1);
    }
}
