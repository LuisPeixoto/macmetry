// Choosing what goes with an app.

import type { Leftover } from "./types.ts";

/** What is chosen before the person says anything: their own, and nothing another app may use. */
export const suggested = (leftovers: readonly Leftover[]): string[] => leftovers.filter((l) => l.removable && !l.shared).map((l) => l.path);

/** The bytes of the chosen leftovers and of the bundle; `null` while the bundle is not measured. */
export function freed(bundle: number | null | undefined, leftovers: readonly Leftover[], chosen: readonly string[]): number | null {
  if (bundle == null) return null;
  return leftovers.filter((l) => chosen.includes(l.path)).reduce((a, l) => a + (l.size ?? 0), bundle);
}

/** Whole days since `usedMs`; `null` when unknown. */
export const daysAgo = (usedMs: number | null, now: number): number | null => (usedMs == null ? null : Math.floor(Math.max(0, now - usedMs) / 86_400_000));
