import type { Settings } from "./types.ts";

/** The settings a new install starts with. Mirrors `Settings::default()` in the Rust shell. */
export function defaultSettings(): Settings {
  return {
    language: "system",
    theme: "light",
    interval_ms: 1000,
    record_history: true,
    record_apps: true,
    network_probe: false,
    menu_bar_enabled: true,
    menu_bar_items: ["cpu", "temp"],
    menu_bar_charts: [],
    menu_bar_split: false,
    widgets_enabled: false,
    widgets: ["cpu", "memory", "battery", "disk", "temp", "network"],
    compact_on_top: false,
    hide_dock_icon: false,
    keep_running: true,
    notifications: true,
    remember_scans: true,
    kwh_price: null,
    currency: "",
    alerts: [
      { id: "disk_low", name: "Startup disk almost full", metric: "disk.free_pct", comparator: "below", threshold: 10, for_secs: 60, cooldown_secs: 21600, enabled: true },
      { id: "temp_critical", name: "Very hot sensor", metric: "temp.max", comparator: "above", threshold: 95, for_secs: 30, cooldown_secs: 900, enabled: true },
      { id: "cpu_high", name: "CPU busy for a while", metric: "cpu.total", comparator: "above", threshold: 90, for_secs: 120, cooldown_secs: 900, enabled: false },
      { id: "memory_critical", name: "Memory pressure is critical", metric: "memory.pressure", comparator: "above", threshold: 1.5, for_secs: 30, cooldown_secs: 900, enabled: false },
      { id: "thermal_heavy", name: "The Mac is slowing down to cool off", metric: "thermal.pressure", comparator: "above", threshold: 1.5, for_secs: 30, cooldown_secs: 900, enabled: false },
      { id: "battery_low", name: "Battery is low", metric: "battery.percent", comparator: "below", threshold: 15, for_secs: 0, cooldown_secs: 1800, enabled: false },
      { id: "drive_failing", name: "A drive may fail", metric: "disk.failing_drives", comparator: "above", threshold: 0.5, for_secs: 0, cooldown_secs: 86400, enabled: true },
      { id: "drive_wear", name: "A drive is wearing out", metric: "disk.wear_pct", comparator: "above", threshold: 80, for_secs: 0, cooldown_secs: 86400, enabled: false },
      { id: "drive_spare", name: "A drive's spare is low", metric: "disk.spare_pct", comparator: "below", threshold: 20, for_secs: 0, cooldown_secs: 86400, enabled: false },
      { id: "drive_hot", name: "A drive is hot", metric: "temp.drive", comparator: "above", threshold: 70, for_secs: 300, cooldown_secs: 3600, enabled: false },
      { id: "temp_unusual", name: "Hotter than usual", metric: "temp.above_usual", comparator: "above", threshold: 15, for_secs: 300, cooldown_secs: 3600, enabled: false },
      { id: "app_unusual", name: "An app is far above its usual", metric: "apps.unusual", comparator: "above", threshold: 0.5, for_secs: 300, cooldown_secs: 3600, enabled: false },
      { id: "memory_growth", name: "An app's memory keeps growing", metric: "apps.memory_growth", comparator: "above", threshold: 2147483648, for_secs: 0, cooldown_secs: 21600, enabled: false },
      { id: "awake_on_battery", name: "Something keeps the Mac awake on battery", metric: "apps.awake_on_battery", comparator: "above", threshold: 0.5, for_secs: 600, cooldown_secs: 3600, enabled: false },
    ],
    presets_version: 3,
  };
}
