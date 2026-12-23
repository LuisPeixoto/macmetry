import { test } from "node:test";
import assert from "node:assert/strict";
import { range } from "./range.ts";

test("no readings means no summary", () => {
  assert.equal(range([]), null);
  assert.equal(range([null, null]), null);
});

test("missing readings are skipped, not counted as zero", () => {
  assert.deepEqual(range([10, null, 30]), { min: 10, avg: 20, max: 30, trend: null });
});

test("the direction needs enough readings and a real change", () => {
  const climb = Array.from({ length: 30 }, (_, i) => i * 2);
  assert.equal(range(climb)?.trend, "rising");
  assert.equal(range([...climb].reverse())?.trend, "falling");
  assert.equal(range(Array(30).fill(40))?.trend, "steady");
  assert.equal(range(climb.slice(0, 11))?.trend, null);
});

test("a change below the floor is steady", () => {
  const jitter = Array.from({ length: 30 }, (_, i) => (i < 15 ? 20 : 22));
  assert.equal(range(jitter, 3)?.trend, "steady");
  assert.equal(range(jitter, 0)?.trend, "steady", "under a tenth of the average");
  assert.equal(range(Array.from({ length: 30 }, (_, i) => (i < 15 ? 20 : 40)), 3)?.trend, "rising");
});

test("an all-zero series is steady", () => {
  assert.equal(range(Array(20).fill(0))?.trend, "steady");
});
