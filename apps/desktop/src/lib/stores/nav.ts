import type { Capabilities } from "../types.ts";

export type ViewId = "overview" | "cpu" | "memory" | "disk" | "network" | "peripherals" | "gpu" | "sensors" | "battery" | "processes" | "app" | "diagnosis" | "timeline" | "history" | "alerts" | "glance" | "apps" | "fleet" | "settings";

export interface NavItem { id: ViewId; icon: string; group: "monitor" | "understand" | "more" | "app" }

export const NAV: NavItem[] = [
  { id: "overview", icon: "overview", group: "monitor" },
  { id: "processes", icon: "processes", group: "monitor" },
  { id: "app", icon: "app", group: "monitor" },
  { id: "cpu", icon: "cpu", group: "monitor" },
  { id: "memory", icon: "memory", group: "monitor" },
  { id: "gpu", icon: "gpu", group: "monitor" },
  { id: "disk", icon: "disk", group: "monitor" },
  { id: "sensors", icon: "sensors", group: "monitor" },
  { id: "battery", icon: "battery", group: "monitor" },
  { id: "network", icon: "network", group: "monitor" },
  { id: "peripherals", icon: "peripherals", group: "monitor" },
  { id: "diagnosis", icon: "diagnosis", group: "understand" },
  { id: "timeline", icon: "timeline", group: "understand" },
  { id: "history", icon: "history", group: "understand" },
  { id: "alerts", icon: "alerts", group: "understand" },
  { id: "glance", icon: "glance", group: "more" },
  { id: "apps", icon: "trash", group: "more" },
  { id: "fleet", icon: "fleet", group: "more" },
  { id: "settings", icon: "settings", group: "app" },
];

/** The views this Mac can show: no energy view where there is neither a battery nor a power reading, no sensors page on a machine that has none. */
export function availableViews(caps: Capabilities | null): NavItem[] {
  if (!caps) return NAV;
  return NAV.filter((item) => {
    if (item.id === "battery") return caps.battery || caps.power;
    if (item.id === "gpu") return caps.gpu;
    if (item.id === "sensors") return caps.temperatures || caps.fans || caps.power;
    return true;
  });
}
