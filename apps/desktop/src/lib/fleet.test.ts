import { test } from "node:test";
import assert from "node:assert/strict";
import { AWAY_MS, macStatus } from "./fleet.ts";
import type { FleetReport } from "./types.ts";

const report = (over: Partial<FleetReport> = {}): FleetReport => ({
  name: "a", chip: "c", macos: "26", cpu_pct: 1, memory_pct: 1, disk_used_pct: 50, temperature_c: 40, energy_today_kwh: 1, drive: "good", alerts: 0, ...over,
});

test("a Mac that stopped answering is away, whatever it last said", () => {
  assert.equal(macStatus(report(), 1_000, 1_000 + AWAY_MS + 1), "away");
  assert.equal(macStatus(report(), null, 0), "away");
  assert.equal(macStatus(null, 1, 1), "away");
  assert.equal(macStatus(report(), undefined, 1e12), "good", "this Mac is always here");
});

test("a full disk comes before other troubles", () => {
  assert.equal(macStatus(report({ disk_used_pct: 96, alerts: 2 }), 0, 0), "disk_full");
  assert.equal(macStatus(report({ alerts: 1 }), 0, 0), "attention");
  assert.equal(macStatus(report({ drive: "replace" }), 0, 0), "attention");
  assert.equal(macStatus(report({ drive: null, disk_used_pct: null }), 0, 0), "good", "what a Mac does not say is not a problem");
});
