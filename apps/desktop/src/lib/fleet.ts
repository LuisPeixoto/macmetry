// How each Mac of the panel is doing.

import type { FleetReport } from "./types.ts";

/** Answers older than this mean the Mac is not there any more; it is asked every 10 seconds. */
export const AWAY_MS = 45_000;

export type MacStatus = "good" | "attention" | "disk_full" | "away";

/** `seenMs` is `undefined` for this Mac, which is always here. */
export function macStatus(report: FleetReport | null, seenMs: number | null | undefined, now: number): MacStatus {
  if (!report || (seenMs !== undefined && (seenMs === null || now - seenMs > AWAY_MS))) return "away";
  if ((report.disk_used_pct ?? 0) >= 90) return "disk_full";
  return report.alerts > 0 || (report.drive !== null && report.drive !== "good") ? "attention" : "good";
}
