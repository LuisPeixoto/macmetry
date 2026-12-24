// What the peripherals screen lists, from what the Mac reports. Pure, so it is tested.

import type { Accessory, Peripherals } from "./types.ts";

export interface BatteryTile {
  key: string;
  name: string;
  /** Which part of a pair of earphones, when the level is not the whole accessory's. */
  part: "left" | "right" | "case" | null;
  percent: number;
  tone: "good" | "warn" | "bad";
}

export function batteryTiles(accessories: Accessory[]): BatteryTile[] {
  return accessories.flatMap((a, i) =>
    ([[null, a.percent], ["left", a.left], ["right", a.right], ["case", a.case]] as const).flatMap(([part, percent]) =>
      percent === null ? [] : [{ key: `${i}:${part}`, name: a.name, part, percent, tone: percent <= 20 ? "bad" as const : percent <= 35 ? "warn" as const : "good" as const }]),
  );
}

export interface DeviceRow {
  key: string;
  name: string;
  vendor: string | null;
  type: "usb" | "hub" | "thunderbolt";
  supports_mbps: number | null;
  speed_mbps: number | null;
  slow: boolean;
  /** The hub it is plugged into; `null` when it is in one of the Mac's own ports. */
  hub: string | null;
}

/** Thunderbolt first, then what is in the Mac's ports, then what is behind each hub. */
export function deviceRows(found: Peripherals): DeviceRow[] {
  const names = new Map(found.usb.map((d) => [d.id, d.name]));
  const usb: DeviceRow[] = found.usb.map((d) => ({
    key: `usb:${d.id}`, name: d.name, vendor: d.vendor, type: d.hub ? "hub" : "usb", supports_mbps: d.supports_mbps, speed_mbps: d.speed_mbps,
    // The same rule as the warnings: a hub is never called slow.
    slow: !d.hub && d.supports_mbps !== null && d.speed_mbps !== null && d.supports_mbps > d.speed_mbps,
    hub: d.parent === null ? null : (names.get(d.parent) ?? ""),
  }));
  usb.sort((a, b) => Number(a.hub !== null) - Number(b.hub !== null) || (a.hub ?? "").localeCompare(b.hub ?? "") || a.name.localeCompare(b.name));
  const thunderbolt: DeviceRow[] = found.thunderbolt.map((d, i) => ({ key: `tb:${i}`, name: d.name, vendor: d.vendor, type: "thunderbolt", supports_mbps: null, speed_mbps: null, slow: false, hub: null }));
  return [...thunderbolt, ...usb];
}
