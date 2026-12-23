import { test } from "node:test";
import assert from "node:assert/strict";
import { appStep, onGrid, since, SLOT_MS } from "./app.ts";
import type { AppPoint } from "./types.ts";

const point = (slot: number, written = 1): AppPoint => ({
  ts_ms: slot * SLOT_MS, cpu_avg: 1, cpu_max: 2, memory_avg: 3, memory_max: 4, read_bytes: 2 * written, written_bytes: written,
});

test("the step is whole slots, wide enough for the number of points", () => {
  assert.equal(appStep(0, 60 * 60_000, 500), SLOT_MS);
  assert.equal(appStep(0, 30 * 86400_000, 360), 2 * 3600_000);
});

test("time the app was not recorded is a gap, not a joined line", () => {
  const grid = onGrid([point(2), point(5)], 6 * SLOT_MS, SLOT_MS);
  assert.deepEqual(grid.times.map((t) => t / SLOT_MS), [2, 3, 4, 5, 6]);
  assert.deepEqual(grid.points.map((p) => p !== null), [true, false, false, true, false]);
  assert.deepEqual(onGrid([], 10, SLOT_MS), { times: [], points: [] });
});

test("bytes are added from a time on", () => {
  assert.deepEqual(since([point(1, 5), point(3, 7)], 2 * SLOT_MS), { read: 14, written: 7 });
});
