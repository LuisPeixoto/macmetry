// Turning a finding into words. The keys are chosen here so they can be tested without a browser.

import type { Finding } from "./types.ts";

/** The message for a finding, under `finding.`: the form that names the app when there is one. */
export function findingKey(f: Finding): string {
  return f.app ? `${f.code}_app` : f.code;
}

/** What can be done about it, under `advice.`. */
export function adviceKey(f: Finding): string {
  if (f.code === "drive_failing") return "drive";
  if (f.code === "disk_almost_full") return "disk";
  return f.app ? "app" : "close";
}

/** Whether quitting the named app can be expected to help. */
export const quitHelps = (f: Finding): boolean => !!f.app && f.code !== "disk_almost_full" && f.code !== "drive_failing";

/** How the number in a finding's sentence reads. */
export function valueKind(f: Finding): "percent" | "bytes" | "rate" {
  if (f.code === "swapping" || f.code === "app_memory_unusual") return "bytes";
  return f.code === "heavy_writes" ? "rate" : "percent";
}

/** Told apart across refreshes, so an ignored finding stays ignored while it lasts. */
export const findingId = (f: Finding): string => `${f.code}:${f.app ?? ""}`;
