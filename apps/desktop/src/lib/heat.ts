// The heat map's layout and the time slowed by heat, worked out from readings. Pure, so it is tested.

import type { HeatColumn, Series } from "./types.ts";

export const HEAT_MINUTES = 60;

/** One row per core over the last hour, oldest first; `null` where there was no reading. */
export function heatRows(columns: HeatColumn[], nowMs: number): (number | null)[][] {
  const last = Math.floor(nowMs / 60_000);
  const byMinute = new Map(columns.map((c) => [c.minute_ms / 60_000, c.usage]));
  const cores = Math.max(0, ...columns.map((c) => c.usage.length));
  return Array.from({ length: cores }, (_, core) =>
    Array.from({ length: HEAT_MINUTES }, (_, i) => byMinute.get(last - HEAT_MINUTES + 1 + i)?.[core] ?? null));
}

/** How long the pressure was above nominal, from the recorded readings. `null` when nothing was recorded. */
export function limitedMs(series: Series | undefined): number | null {
  if (!series?.points.length) return null;
  return series.points.filter((p) => p.max >= 1).length * series.resolution_ms;
}
