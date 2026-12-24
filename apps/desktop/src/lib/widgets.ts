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
