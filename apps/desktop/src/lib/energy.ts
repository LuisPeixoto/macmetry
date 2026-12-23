// What the energy screen works out from the recorded days. Pure, so it is tested.

import type { DayEnergy, Point } from "./types.ts";

const DAY = 86400_000;

/** The day `ms` falls in where the person is, counted the way the store counts them. */
export const localDay = (ms: number, offsetMs: number): number => Math.floor((ms + offsetMs) / DAY);

export interface Total {
  kwh: number;
  /** Some of it counts only the parts that report their power, so the Mac used more. */
  partial: boolean;
}

const add = (days: DayEnergy[]): Total | null =>
  days.length ? { kwh: days.reduce((a, d) => a + d.kwh, 0), partial: days.some((d) => d.basis === "parts") } : null;

/** The energy of today and of this month so far; `null` when nothing was recorded. */
export function totals(days: DayEnergy[], today: number): { today: Total | null; month: Total | null } {
  const month = (day: number) => new Date(day * DAY).toISOString().slice(0, 7);
  return {
    today: add(days.filter((d) => d.day === today)),
    month: add(days.filter((d) => d.day <= today && month(d.day) === month(today))),
  };
}

/** What the energy cost, only when the person gave a price. */
export const cost = (kwh: number | null, price: number | null): number | null => (kwh === null || price === null ? null : kwh * price);

/** Every step of the range, with `null` where nothing was recorded, so a chart breaks the line there. */
export function evenly(points: Point[], fromMs: number, toMs: number, step: number): { times: number[]; values: (number | null)[] } {
  if (!points.length || step <= 0) return { times: [], values: [] };
  const byStep = new Map(points.map((p) => [Math.floor(p.ts_ms / step), p.avg]));
  const first = Math.max(Math.floor(fromMs / step), Math.floor(points[0].ts_ms / step));
  const last = Math.max(first, Math.floor(toMs / step));
  const slots = Array.from({ length: last - first + 1 }, (_, i) => first + i);
  return { times: slots.map((s) => s * step), values: slots.map((s) => byStep.get(s) ?? null) };
}
