import { test } from "node:test";
import assert from "node:assert/strict";
import { DAY_MS, daysCovered, firstToShow, lifeLeft, wearPerDay, writtenPerDay } from "./health.ts";
import type { DriveDay, DriveReport } from "./types.ts";

const day = (day: number, written: number | null, used: number | null = 1): DriveDay => ({ day, written_bytes: written, percentage_used: used, spare_pct: null, media_errors: null });

test("written per day is the difference between consecutive days, and a missed day is a gap", () => {
  const got = writtenPerDay([day(10, 100), day(11, 150), day(13, 400), day(14, 410)]);
  assert.deepEqual(got.values, [50, null, null, 10]);
  assert.deepEqual(got.times, [11, 12, 13, 14].map((d) => d * DAY_MS));
  assert.deepEqual(writtenPerDay([]), { times: [], values: [] });
});

test("only the window asked for is shown", () => {
  const history = Array.from({ length: 40 }, (_, i) => day(i, i * 5));
  assert.equal(writtenPerDay(history).values.length, 30);
  assert.equal(wearPerDay(history, 7).values.length, 7);
  assert.equal(daysCovered(history), 40);
  assert.equal(daysCovered([]), 0);
});

test("the life left is said in the unit that fits", () => {
  assert.deepEqual(lifeLeft(9000), { key: "over", n: 10 });
  assert.deepEqual(lifeLeft(800), { key: "years", n: 2 });
  assert.deepEqual(lifeLeft(90), { key: "days", n: 90 });
  assert.equal(lifeLeft(null), null);
});

test("the worst drive opens first", () => {
  const drive = (id: string, grade: DriveReport["grade"]) => ({ id, grade }) as DriveReport;
  assert.equal(firstToShow([drive("a", "unknown"), drive("b", "good"), drive("c", "attention")]), "c");
  assert.equal(firstToShow([drive("a", "good"), drive("b", "good")]), "a");
  assert.equal(firstToShow([]), null);
});
