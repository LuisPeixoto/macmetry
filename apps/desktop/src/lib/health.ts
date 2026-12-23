// What the Health tab works out from what the drives and the history say. Pure, so it is tested.

import type { DriveDay, DriveReport, Grade } from "./types.ts";

export const DAY_MS = 86_400_000;
/** Days of history before a lifetime is estimated; mirrors `ESTIMATE_DAYS` in Rust. */
export const ESTIMATE_DAYS = 14;

/** A verdict is always a symbol and a word, never a colour alone. */
export const GRADE: Record<Grade, { mark: string; tone: "good" | "warn" | "bad" | "none" }> = {
  good: { mark: "✓", tone: "good" },
  attention: { mark: "!", tone: "warn" },
  replace: { mark: "✕", tone: "bad" },
  unknown: { mark: "–", tone: "none" },
};

/** How many calendar days the history covers, counting both ends. */
export const daysCovered = (history: DriveDay[]): number => (history.length ? history[history.length - 1].day - history[0].day + 1 : 0);

export interface Daily { times: number[]; values: (number | null)[] }

/** Bytes written on each of the last `window` days. A day without a reading is a gap, not a zero. */
export function writtenPerDay(history: DriveDay[], window = 30): Daily {
  const last = history.at(-1)?.day;
  if (last === undefined) return { times: [], values: [] };
  const byDay = new Map(history.map((d) => [d.day, d.written_bytes]));
  const first = Math.max(history[0].day + 1, last - window + 1);
  const times: number[] = [];
  const values: (number | null)[] = [];
  for (let day = first; day <= last; day++) {
    const now = byDay.get(day);
    const before = byDay.get(day - 1);
    times.push(day * DAY_MS);
    values.push(now != null && before != null ? Math.max(0, now - before) : null);
  }
  return { times, values };
}

/** Life used on each of the last `window` days. */
export function wearPerDay(history: DriveDay[], window = 365): Daily {
  const last = history.at(-1)?.day;
  if (last === undefined) return { times: [], values: [] };
  const byDay = new Map(history.map((d) => [d.day, d.percentage_used]));
  const first = Math.max(history[0].day, last - window + 1);
  const days = Array.from({ length: last - first + 1 }, (_, i) => first + i);
  return { times: days.map((d) => d * DAY_MS), values: days.map((d) => byDay.get(d) ?? null) };
}

/** How the life left is said: the words are translated by the caller. `null` when there is nothing to say. */
export function lifeLeft(days: number | null | undefined): { key: "over" | "years" | "days"; n: number } | null {
  if (days == null) return null;
  if (days > 3650) return { key: "over", n: 10 };
  if (days > 365) return { key: "years", n: Math.round(days / 365) };
  return { key: "days", n: Math.round(days) };
}

/** The drive to open first: the one that most needs attention, else the first. */
export function firstToShow(drives: DriveReport[]): string | null {
  const rank: Record<Grade, number> = { replace: 3, attention: 2, good: 1, unknown: 0 };
  return drives.reduce<DriveReport | null>((best, d) => (!best || rank[d.grade] > rank[best.grade] ? d : best), null)?.id ?? null;
}
