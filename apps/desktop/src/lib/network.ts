// What the network screen shows, put together from the live speeds and the recorded use. Pure, so it is tested.

import { num, type Locale } from "./format.ts";
import type { AppSpeed, Connection, NetworkUsage } from "./types.ts";

export interface NetRow {
  key: string;
  name: string;
  /** `null` when the app is not using the network now. */
  rx_bps: number | null;
  tx_bps: number | null;
  connections: number;
  /** `null` when nothing is recorded for it. */
  today: number | null;
  month: number | null;
}

/** One row per app, whether it is moving something now, was recorded, or both; the busiest now comes first. */
export function rows(live: AppSpeed[], usage: NetworkUsage | null): NetRow[] {
  const all = new Map<string, NetRow>();
  const row = (name: string, isApp: boolean): NetRow => {
    const key = `${isApp ? "app" : "program"}:${name}`;
    let found = all.get(key);
    if (!found) all.set(key, (found = { key, name, rx_bps: null, tx_bps: null, connections: 0, today: null, month: null }));
    return found;
  };
  for (const a of live) Object.assign(row(a.name, a.is_app), { rx_bps: a.rx_bps, tx_bps: a.tx_bps, connections: a.connections });
  for (const a of usage?.apps ?? []) Object.assign(row(a.name, a.is_app), { today: a.today_rx + a.today_tx, month: a.month_rx + a.month_tx });
  const speed = (r: NetRow) => (r.rx_bps ?? 0) + (r.tx_bps ?? 0);
  return [...all.values()].sort((a, b) => speed(b) - speed(a) || (b.month ?? 0) - (a.month ?? 0) || a.name.localeCompare(b.name));
}

/** What every app moved today and this month together; `null` when nothing is recorded. */
export function totals(usage: NetworkUsage | null): { today: number; month: number } | null {
  if (!usage?.apps.length) return null;
  return usage.apps.reduce((sum, a) => ({ today: sum.today + a.today_rx + a.today_tx, month: sum.month + a.month_rx + a.month_tx }), { today: 0, month: 0 });
}

/** A link speed, in the steps of 1000 that networks count in. */
export function linkSpeed(bitsPerSecond: number | null, locale: Locale): string {
  if (!bitsPerSecond) return "–";
  const [size, unit] = bitsPerSecond >= 1e9 ? [1e9, "Gb/s"] : bitsPerSecond >= 1e6 ? [1e6, "Mb/s"] : [1e3, "kb/s"];
  const value = bitsPerSecond / size;
  return `${num(value, Number.isInteger(value) ? 0 : 1, locale)} ${unit}`;
}

/** Connections to the same place written once, with how many there are. */
export function grouped(connections: Connection[]): (Connection & { count: number })[] {
  const found = new Map<string, Connection & { count: number }>();
  for (const c of connections) {
    const key = `${c.protocol} ${c.address} ${c.port}`;
    const same = found.get(key);
    if (same) same.count++;
    else found.set(key, { ...c, count: 1 });
  }
  return [...found.values()];
}

/** Whether the recorded hour says more than what was seen live: right after recording starts, it does not. */
export function longer(recorded: number[], live: number[]): boolean {
  const span = (times: number[]) => (times.length > 1 ? times[times.length - 1] - times[0] : 0);
  return span(recorded) > span(live);
}
