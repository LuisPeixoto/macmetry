// What the app page works out from the recorded history. Pure, so it is tested.

import type { AppPoint } from "./types.ts";

/** The history keeps one row per app and five minutes. */
export const SLOT_MS = 5 * 60_000;

/** The time one point covers, the same way the store steps a wide range. */
export function appStep(fromMs: number, toMs: number, maxPoints: number): number {
  return Math.ceil(Math.max((toMs - fromMs) / Math.max(1, maxPoints), SLOT_MS) / SLOT_MS) * SLOT_MS;
}

/** Every step from the first recorded point to the end, with `null` where the app was not recorded, so a chart
 * breaks the line there instead of joining the two sides. */
export function onGrid(points: AppPoint[], toMs: number, step: number): { times: number[]; points: (AppPoint | null)[] } {
  if (!points.length) return { times: [], points: [] };
  const byTime = new Map(points.map((p) => [Math.floor(p.ts_ms / step), p]));
  const first = Math.floor(points[0].ts_ms / step);
  const last = Math.max(first, Math.floor(toMs / step));
  const slots = Array.from({ length: last - first + 1 }, (_, i) => first + i);
  return { times: slots.map((s) => s * step), points: slots.map((s) => byTime.get(s) ?? null) };
}

/** Bytes written and read since a time. */
export function since(points: AppPoint[], fromMs: number): { read: number; written: number } {
  return points.filter((p) => p.ts_ms >= fromMs).reduce((a, p) => ({ read: a.read + p.read_bytes, written: a.written + p.written_bytes }), { read: 0, written: 0 });
}

/** The start of the day `ms` falls in, where the person is. */
export const midnight = (ms: number): number => new Date(ms).setHours(0, 0, 0, 0);
