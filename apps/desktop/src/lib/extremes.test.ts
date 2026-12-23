import assert from "node:assert/strict";
import { test } from "node:test";
import { widen } from "./extremes.ts";

test("keeps the lowest and highest, and what was not read", () => {
  const first = widen({}, [["a", 50], ["b", 30]]);
  const then = widen(widen(first, [["a", 70]]), [["a", 40]]);
  assert.deepEqual(then, { a: { min: 40, max: 70 }, b: { min: 30, max: 30 } });
  assert.deepEqual(first.a, { min: 50, max: 50 }, "the earlier record is not changed");
});
