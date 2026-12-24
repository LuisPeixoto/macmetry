import { test } from "node:test";
import assert from "node:assert/strict";
import { daysAgo, freed, suggested } from "./apps.ts";
import type { Leftover } from "./types.ts";

const left = (path: string, removable: boolean, shared: boolean, size: number | null = 10): Leftover => ({ path, kind: "caches", size, removable, shared });
const all = [left("mine", true, false), left("shared", true, true), left("system", false, false), left("unmeasured", true, false, null)];

test("only the person's own, unshared leftovers are chosen at first", () => {
  assert.deepEqual(suggested(all), ["mine", "unmeasured"]);
});

test("the total counts what is chosen, and waits for the bundle to be measured", () => {
  assert.equal(freed(100, all, ["mine", "shared", "unmeasured"]), 120);
  assert.equal(freed(null, all, ["mine"]), null);
});

test("days since an app was used", () => {
  assert.equal(daysAgo(null, 0), null);
  assert.equal(daysAgo(0, 86_400_000 * 2 + 5), 2);
  assert.equal(daysAgo(1000, 0), 0, "a date ahead of the clock is today");
});
