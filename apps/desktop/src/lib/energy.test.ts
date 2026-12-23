import { test } from "node:test";
import assert from "node:assert/strict";
import { cost, evenly, localDay, totals } from "./energy.ts";
import type { DayEnergy } from "./types.ts";

const day = (iso: string) => Date.parse(`${iso}T00:00:00Z`) / 86400_000;
const d = (iso: string, kwh: number, basis: DayEnergy["basis"] = "system"): DayEnergy => ({ day: day(iso), kwh, minutes: 60, basis });

test("today and the month are added apart, and a partial day says so", () => {
  const days = [d("2026-11-30", 5, "parts"), d("2026-12-01", 1), d("2026-12-23", 0.5)];
  const out = totals(days, day("2026-12-23"));
  assert.deepEqual(out.today, { kwh: 0.5, partial: false });
  assert.deepEqual(out.month, { kwh: 1.5, partial: false }, "November is not counted");
  assert.equal(totals([d("2026-12-02", 1, "parts"), ...days.slice(2)], day("2026-12-23")).month!.partial, true);
  assert.deepEqual(totals([], day("2026-12-23")), { today: null, month: null }, "nothing recorded is not 0 kWh");
});

test("the day follows the person's time zone", () => {
  const late = Date.parse("2026-12-24T01:00:00Z");
  assert.equal(localDay(late, -3 * 3600_000), day("2026-12-23"));
  assert.equal(localDay(late, 0), day("2026-12-24"));
});

test("without a price there is no cost", () => {
  assert.equal(cost(2, 0.5), 1);
  assert.equal(cost(2, null), null);
  assert.equal(cost(null, 0.5), null);
});

test("a gap in the history stays a gap", () => {
  const p = (ts_ms: number, avg: number) => ({ ts_ms, avg, min: avg, max: avg });
  assert.deepEqual(evenly([p(100, 90), p(400, 80)], 0, 500, 100), { times: [100, 200, 300, 400, 500], values: [90, null, null, 80, null] });
  assert.deepEqual(evenly([], 0, 500, 100), { times: [], values: [] });
});
