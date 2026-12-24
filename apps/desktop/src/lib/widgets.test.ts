import { test } from "node:test";
import assert from "node:assert/strict";
import { BARS, chartBars, compactReadings, menuBarReadings, widgetCards } from "./widgets.ts";
import type { Snapshot } from "./types.ts";

const words = {
  t: (key: string, params?: Record<string, string>) => (params ? `${key}(${Object.values(params).join()})` : key),
  fmt: {
    percent: (v: number) => `${Math.round(v)}%`,
    disk: (v: number) => `${v}B`,
    rate: (v: number) => `${v}/s`,
    temp: (v: number) => `${v}°`,
    minutes: (v: number) => `${v}min`,
    watts: (v: number) => `${v}W`,
  },
};
const all = ["cpu", "memory", "battery", "disk", "temp", "network"];

const bare = { cpu: { total_pct: 62 }, memory: null, disks: null, network: null, sensors: null, battery: null, thermal_pressure: null, gpus: [], power: null } as unknown as Snapshot;

test("a card with nothing to report is left out", () => {
  assert.deepEqual(widgetCards(bare, all, null, words), [{ id: "cpu", name: "widgets.card.cpu", value: "62%", note: null }]);
  assert.deepEqual(widgetCards(bare, ["battery", "disk"], null, words), []);
});

test("the usual load shows only once it is known", () => {
  assert.equal(widgetCards(bare, ["cpu"], 18, words)[0].note, "widgets.usual(18%)");
});

test("cards come in the order chosen, and time left only when macOS gives it", () => {
  const laptop = { ...bare, battery: { percent: 64, minutes_remaining: 130, state: "discharging" } } as unknown as Snapshot;
  assert.deepEqual(widgetCards(laptop, ["battery", "cpu"], null, words).map((c) => [c.id, c.note]), [["battery", "130min"], ["cpu", null]]);
  const unknown = { ...bare, battery: { percent: 64, minutes_remaining: null, state: "charging" } } as unknown as Snapshot;
  assert.equal(widgetCards(unknown, ["battery"], null, words)[0].note, "battery.state.charging");
});

test("the compact window shows only what the Mac reports", () => {
  assert.deepEqual(compactReadings(bare, words), [{ id: "cpu", name: "compact.cpu", value: "62%" }]);
  const full = { ...bare, memory: { used: 1, total: 4 }, power: { cpu_w: 28 } } as unknown as Snapshot;
  assert.deepEqual(compactReadings(full, words).map((r) => r.value), ["62%", "25%", "28W"]);
});

test("the menu bar preview reads like the menu bar", () => {
  const full = { ...bare, memory: { used: 1, total: 4 }, network: { interfaces: [{ kind: "ethernet", rx_bps: 3_400_000, tx_bps: 812_000 }] } } as unknown as Snapshot;
  assert.deepEqual(menuBarReadings(full, ["memory", "gpu", "cpu", "network", "battery"]).map((r) => r.text), ["MEM 25%", "CPU 62%", "↓3.4M ↑812K"]);
});

test("chart bars are padded, keep gaps and hold quiet traffic low", () => {
  assert.deepEqual(chartBars("cpu", {}), Array(BARS).fill(null));
  assert.deepEqual(chartBars("cpu", { "cpu.total": [100, null, 250] }).slice(-3), [1, null, 1]);
  assert.equal(chartBars("network", { "net.rx_bps": [2000], "net.tx_bps": [1000] })[BARS - 1], 0.03);
});
