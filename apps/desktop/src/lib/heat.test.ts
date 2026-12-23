import { test } from "node:test";
import assert from "node:assert/strict";
import { heatRows, limitedMs, HEAT_MINUTES } from "./heat.ts";

test("minutes without a reading stay empty", () => {
  const rows = heatRows([{ minute_ms: 60_000 * 100, usage: [1, 2] }, { minute_ms: 60_000 * 102, usage: [3, 4] }], 60_000 * 102 + 5);
  assert.equal(rows.length, 2);
  assert.equal(rows[0].length, HEAT_MINUTES);
  assert.deepEqual(rows[0].slice(-3), [1, null, 3]);
  assert.deepEqual(heatRows([], 0), []);
});

test("time slowed by heat counts the recorded readings above nominal", () => {
  const point = (max: number) => ({ ts_ms: 0, avg: 0, min: 0, max });
  assert.equal(limitedMs({ metric: "thermal.pressure", resolution_ms: 60_000, points: [point(0), point(1), point(3)] }), 120_000);
  assert.equal(limitedMs({ metric: "thermal.pressure", resolution_ms: 60_000, points: [] }), null);
  assert.equal(limitedMs(undefined), null);
});
