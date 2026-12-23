//! Telling a value that keeps climbing from one that only moves around.

/// How many parts the history is cut into.
const PARTS: usize = 4;
/// Fewer readings than this say nothing about a direction.
const MIN_POINTS: usize = 12;

/// How much a series grew, when it grew all the way: every quarter of the time averages higher than the one before,
/// and even the lowest reading of the last quarter is above the highest of the first. A value that rises and falls,
/// like a cache being filled and emptied, is not growth.
///
/// `points` are `(timestamp_ms, value)` in time order. `None` when there is too little to tell (fewer than
/// `min_span_ms` of history) or it did not grow by `min_growth`.
pub fn steady_growth(points: &[(u64, f64)], min_span_ms: u64, min_growth: f64) -> Option<f64> {
    if points.len() < MIN_POINTS {
        return None;
    }
    let span = points.last()?.0.saturating_sub(points.first()?.0);
    if span < min_span_ms {
        return None;
    }
    let size = points.len() / PARTS;
    let parts: Vec<&[(u64, f64)]> = (0..PARTS)
        .map(|i| if i == PARTS - 1 { &points[i * size..] } else { &points[i * size..(i + 1) * size] })
        .collect();
    let mean = |p: &[(u64, f64)]| p.iter().map(|x| x.1).sum::<f64>() / p.len() as f64;
    if !parts.windows(2).all(|w| mean(w[1]) > mean(w[0])) {
        return None;
    }
    let first_high = parts[0].iter().map(|x| x.1).fold(f64::MIN, f64::max);
    let last_low = parts[PARTS - 1].iter().map(|x| x.1).fold(f64::MAX, f64::min);
    let growth = mean(parts[PARTS - 1]) - mean(parts[0]);
    (last_low > first_high && growth >= min_growth).then_some(growth)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    fn series(values: impl IntoIterator<Item = f64>) -> Vec<(u64, f64)> {
        values.into_iter().enumerate().map(|(i, v)| (i as u64 * 5 * MIN, v)).collect()
    }

    #[test]
    fn a_steady_climb_is_growth() {
        let points = series((0..48).map(|i| 100.0 + f64::from(i) * 10.0));
        let growth = steady_growth(&points, 60 * MIN, 100.0).expect("it grows");
        assert!(growth > 300.0, "{growth}");
    }

    #[test]
    fn going_up_and_down_is_not_growth() {
        let points = series((0..48).map(|i| if i % 2 == 0 { 100.0 } else { 900.0 }));
        assert_eq!(steady_growth(&points, 60 * MIN, 1.0), None);
        // A climb that ends back where it began is not growth either.
        let bump = series((0..48).map(|i| if (12..36).contains(&i) { 900.0 } else { 100.0 }));
        assert_eq!(steady_growth(&bump, 60 * MIN, 1.0), None);
    }

    #[test]
    fn small_short_or_scarce_growth_does_not_count() {
        let points = series((0..48).map(|i| 1_000.0 + f64::from(i)));
        assert_eq!(steady_growth(&points, 60 * MIN, 500.0), None, "too small");
        assert_eq!(steady_growth(&points[..13], 24 * 60 * MIN, 1.0), None, "too short");
        assert_eq!(steady_growth(&points[..11], 0, 1.0), None, "too few readings");
        assert_eq!(steady_growth(&[], 0, 0.0), None);
    }

    #[test]
    fn a_flat_series_has_no_growth() {
        assert_eq!(steady_growth(&series([5.0; 40]), 60 * MIN, 0.0), None);
    }
}
