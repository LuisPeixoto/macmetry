// What each desktop card says, from one reading. A card with nothing to report is left out.

import { metricValue } from "./metrics.ts";
import type { Snapshot } from "./types.ts";

export interface WidgetCard { id: string; name: string; value: string; note: string | null }

interface Words {
  t: (key: string, params?: Record<string, string>) => string;
  fmt: {
    percent: (v: number) => string;
    disk: (v: number) => string;
    rate: (v: number) => string;
    temp: (v: number) => string;
    minutes: (v: number) => string;
  };
}

/** The chosen cards, in the chosen order. `usual` is the processor's usual load now, `null` while still learning. */
export function widgetCards(s: Snapshot, chosen: string[], usual: number | null, { t, fmt }: Words): WidgetCard[] {
  const card = (id: string): Omit<WidgetCard, "id" | "name"> | null => {
    switch (id) {
      case "cpu":
        return s.cpu ? { value: fmt.percent(s.cpu.total_pct), note: usual == null ? null : t("widgets.usual", { value: fmt.percent(usual) }) } : null;
      case "memory":
        return s.memory?.total ? { value: fmt.percent((s.memory.used / s.memory.total) * 100), note: t(`pressure.${s.memory.pressure}`) } : null;
      case "battery": {
        if (!s.battery) return null;
        const left = s.battery.minutes_remaining;
        return { value: fmt.percent(s.battery.percent), note: left ? fmt.minutes(left) : t(`battery.state.${s.battery.state}`) };
      }
      case "disk": {
        const volume = s.disks?.volumes.find((v) => v.mount_point === "/") ?? s.disks?.volumes[0];
        return volume ? { value: fmt.disk(volume.free), note: t("widgets.free") } : null;
      }
      case "temp": {
        const degrees = metricValue("temp.cpu", s) ?? metricValue("temp.max", s);
        return degrees == null ? null : { value: fmt.temp(degrees), note: s.thermal_pressure ? t(`thermal.${s.thermal_pressure}`) : null };
      }
      case "network": {
        const down = metricValue("net.rx_bps", s);
        const up = metricValue("net.tx_bps", s);
        return down == null ? null : { value: fmt.rate(down), note: up == null ? null : `↑ ${fmt.rate(up)}` };
      }
      default:
        return null;
    }
  };
  return chosen.flatMap((id) => {
    const found = card(id);
    return found ? [{ id, name: t(`widgets.card.${id}`), ...found }] : [];
  });
}

/** The compact window's numbers: processor, memory, temperature and power, each only where there is one. */
export function compactReadings(s: Snapshot, { t, fmt }: Words & { fmt: { watts: (v: number) => string } }): { id: string; name: string; value: string }[] {
  const memory = metricValue("memory.used_pct", s);
  const degrees = metricValue("temp.cpu", s) ?? metricValue("temp.max", s);
  const watts = metricValue("power.cpu", s);
  return [
    { id: "cpu", value: s.cpu ? fmt.percent(s.cpu.total_pct) : null },
    { id: "memory", value: memory == null ? null : fmt.percent(memory) },
    { id: "temp", value: degrees == null ? null : fmt.temp(degrees) },
    { id: "power", value: watts == null ? null : fmt.watts(watts) },
  ].flatMap(({ id, value }) => (value == null ? [] : [{ id, name: t(`compact.${id}`), value }]));
}

/** Readings that can carry a small chart in the menu bar, and how many readings a chart holds. */
export const CHART_ITEMS = ["cpu", "memory", "gpu", "network"];
export const BARS = 8;

const rate = (bps: number): string => {
  const b = Math.max(0, bps);
  if (b >= 1e9) return `${(b / 1e9).toFixed(1)}G`;
  if (b >= 1e6) return `${(b / 1e6).toFixed(1)}M`;
  return b >= 1e3 ? `${(b / 1e3).toFixed(0)}K` : `${b.toFixed(0)}B`;
};

/** The menu bar as the app writes it (see `title.rs`), for the preview. */
export function menuBarReadings(s: Snapshot, items: string[]): { id: string; text: string }[] {
  const of = (key: string) => metricValue(key, s);
  const show = (v: number | null, make: (v: number) => string) => (v == null ? null : make(v));
  const text = (id: string): string | null => {
    switch (id) {
      case "cpu": return show(of("cpu.total"), (v) => `CPU ${v.toFixed(0)}%`);
      case "memory": return show(of("memory.used_pct"), (v) => `MEM ${v.toFixed(0)}%`);
      case "temp": return show(of("temp.cpu") ?? of("temp.max"), (v) => `${v.toFixed(0)}°`);
      case "power": return show(of("power.cpu"), (v) => `${v.toFixed(0)}W`);
      case "network": return s.network ? `↓${rate(of("net.rx_bps") ?? 0)} ↑${rate(of("net.tx_bps") ?? 0)}` : null;
      case "gpu": return show(of("gpu.utilization"), (v) => `GPU ${v.toFixed(0)}%`);
      case "battery": return show(of("battery.percent"), (v) => `BAT ${v.toFixed(0)}%`);
      default: return null;
    }
  };
  return items.flatMap((id) => {
    const found = text(id);
    return found == null ? [] : [{ id, text: found }];
  });
}

/** The heights of a chart's bars from 0 to 1, oldest first, as `menu_image.rs` draws them. */
export function chartBars(item: string, series: Record<string, (number | null)[]>): (number | null)[] {
  const last = (key: string) => (series[key] ?? []).slice(-BARS);
  let values: (number | null)[];
  if (item === "network") {
    const up = last("net.tx_bps");
    values = last("net.rx_bps").map((down, i) => (down == null && up[i] == null ? null : (down ?? 0) + (up[i] ?? 0)));
  } else {
    values = last(item === "cpu" ? "cpu.total" : item === "memory" ? "memory.used_pct" : "gpu.utilization");
  }
  const top = item === "network" ? Math.max(100_000, ...values.map((v) => v ?? 0)) : 100;
  return [...Array<null>(BARS - values.length).fill(null), ...values.map((v) => (v == null ? null : Math.min(1, Math.max(0, v / top))))];
}
