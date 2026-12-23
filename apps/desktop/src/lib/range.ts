// Lowest, average, highest and direction of a live series, shown beside the current value.

export type Trend = "rising" | "steady" | "falling";

export interface Range {
  min: number;
  avg: number;
  max: number;
  /** `null` until there are enough readings to say. */
  trend: Trend | null;
}

/** Fewer readings than this say nothing about a direction. */
const MIN_FOR_TREND = 12;

/**
 * Summarizes the readings the Mac provided; `null` when there are none. The direction compares the last third with the
 * first third, and a difference under `floor` (in the value's own unit) or 10% of the average is "steady".
 */
export function range(values: readonly (number | null)[], floor = 0): Range | null {
  const v = values.filter((x): x is number => x !== null && Number.isFinite(x));
  if (!v.length) return null;
  let min = v[0], max = v[0], sum = 0;
  for (const x of v) {
    if (x < min) min = x;
    if (x > max) max = x;
    sum += x;
  }
  const avg = sum / v.length;
  let trend: Trend | null = null;
  if (v.length >= MIN_FOR_TREND) {
    const third = Math.floor(v.length / 3);
    const mean = (a: number[]) => a.reduce((s, x) => s + x, 0) / a.length;
    const change = mean(v.slice(-third)) - mean(v.slice(0, third));
    trend = Math.abs(change) <= Math.max(floor, Math.abs(avg) * 0.1) ? "steady" : change > 0 ? "rising" : "falling";
  }
  return { min, avg, max, trend };
}
