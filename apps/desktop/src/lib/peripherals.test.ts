import { test } from "node:test";
import assert from "node:assert/strict";
import { batteryTiles, deviceRows } from "./peripherals.ts";

const usb = (id: number, name: string, speed_mbps: number, supports_mbps: number | null, parent: number | null, hub = false) =>
  ({ id, name, vendor: null, speed_mbps, supports_mbps, hub, parent });

test("each reported level is one tile and nothing else is", () => {
  const tiles = batteryTiles([{ name: "Buds", percent: null, left: 82, right: 30, case: null }, { name: "Mouse", percent: 0, left: null, right: null, case: null }]);
  assert.deepEqual(tiles.map((t) => [t.name, t.part, t.percent, t.tone]), [["Buds", "left", 82, "good"], ["Buds", "right", 30, "warn"], ["Mouse", null, 0, "bad"]]);
});

test("devices are listed by where they are plugged, and a hub is never slow", () => {
  const rows = deviceRows({
    usb: [usb(3, "Disk", 480, 5000, 1), usb(1, "Hub", 480, 5000, null, true), usb(2, "Keys", 12, null, null), usb(4, "Orphan", 12, null, 99)],
    thunderbolt: [{ name: "Dock", vendor: null }], accessories: [], slow: [],
  });
  assert.deepEqual(rows.map((r) => [r.name, r.type, r.hub, r.slow]), [
    ["Dock", "thunderbolt", null, false], ["Hub", "hub", null, false], ["Keys", "usb", null, false], ["Orphan", "usb", "", false], ["Disk", "usb", "Hub", true],
  ]);
});
