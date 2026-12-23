import { test } from "node:test";
import assert from "node:assert/strict";
import { findRow, location, rowsFor, type Row } from "./processes.ts";
import type { ProcessSample } from "./types.ts";

const p = (pid: number, ppid: number, app: string | null, over: Partial<ProcessSample> = {}): ProcessSample => ({
  pid, ppid, app, name: `p${pid}`, user: "luis", cpu_pct: 1, memory_bytes: 100, threads: 1, disk_read_bps: 0,
  disk_write_bps: 0, started_ms: 1000 * pid, cpu_time_ms: 10, peak_memory_bytes: 150, wakeups_per_s: 2, power_w: null,
  translated: null, path: null, ...over,
});
const keys = (rows: Row[]): string[] => rows.map((r) => r.key);
const count = (rows: Row[]): number => rows.reduce((a, r) => a + 1 + count(r.children), 0);

test("an app's processes are added together, and a peak is not invented", () => {
  const rows = rowsFor([p(2, 1, "Chrome", { started_ms: 500 }), p(3, 2, "Chrome"), p(4, 1, "Notes"), p(5, 1, null)], "apps");
  assert.deepEqual(keys(rows).sort(), ["aChrome", "p4", "p5"]);
  const chrome = findRow(rows, "aChrome")!;
  assert.deepEqual([chrome.count, chrome.cpu_pct, chrome.memory_bytes, chrome.wakeups_per_s], [2, 2, 200, 4]);
  assert.equal(chrome.peak_memory_bytes, null);
  assert.equal(chrome.started_ms, 500);
  assert.equal(chrome.lead.pid, 2);
  assert.equal(chrome.translated, null);
  assert.equal(findRow(rows, "p3")!.name, "p3");
  assert.equal(findRow(rows, "p4")!.name, "Notes", "a lone process takes the app's name");
});

test("the tree follows the parents", () => {
  const rows = rowsFor([p(10, 1, null), p(11, 10, null), p(12, 11, null), p(13, 999, null)], "tree");
  assert.deepEqual(keys(rows), ["p10", "p13"]);
  assert.deepEqual(keys(rows[0].children), ["p11"]);
  assert.deepEqual(keys(rows[0].children[0].children), ["p12"]);
});

test("a loop of parents does not hang and loses no process", () => {
  const rows = rowsFor([p(1, 2, null), p(2, 1, null), p(3, 3, null), p(4, 2, null)], "tree");
  assert.equal(count(rows), 4);
  assert.equal(findRow(rows, "p4")!.name, "p4");
});

test("the list is one row for each process", () => {
  assert.deepEqual(keys(rowsFor([p(1, 0, "A"), p(2, 1, "A")], "list")), ["p1", "p2"]);
});

test("the location of a program in an app is the app", () => {
  assert.equal(location("/Applications/A.app/Contents/MacOS/A"), "/Applications/A.app");
  assert.equal(location("/usr/libexec/thing"), "/usr/libexec/thing");
});

test("power is added up where it is reported and stays unknown where none is", () => {
  const rows = rowsFor([p(1, 0, "A", { power_w: 1.5 }), p(2, 0, "A"), p(3, 0, "B"), p(4, 0, "B")], "apps");
  assert.equal(findRow(rows, "aA")!.power_w, 1.5);
  assert.equal(findRow(rows, "aB")!.power_w, null, "not 0 W");
});
