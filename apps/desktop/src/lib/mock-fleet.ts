// Demo Macs for the interface in a plain browser.

import type { FleetReport, FleetStatus, Pairing } from "./types.ts";

const report = (name: string, chip: string, cpu: number, memory: number, disk: number, temp: number, kwh: number, drive: FleetReport["drive"], alerts: number, macos: string): FleetReport => ({
  name, chip, macos, cpu_pct: cpu, memory_pct: memory, disk_used_pct: disk, temperature_c: temp, energy_today_kwh: kwh, drive, alerts,
});

export function demoFleetStatus(enabled: boolean, pairing: Pairing): FleetStatus {
  if (!enabled) return { enabled, error: null, address: null, this: null, peers: [], found: [], pairing: { state: "closed" } };
  return {
    enabled,
    error: null,
    address: "Book.local:47651",
    this: report("MacBook Pro", "Apple M3 Pro", 62, 86, 71, 78, 0.36, "good", 1, "15.2"),
    peers: [
      { key: "a1", name: "Mac mini", report: report("Mac mini", "Apple M2", 12, 48, 54, 44, 0.11, "good", 0, "15.2"), seen_ms: Date.now() - 4_000 },
      { key: "b2", name: "iMac", report: report("iMac", "Intel i5", 21, 63, 96, 58, 0.52, "attention", 2, "14.7"), seen_ms: Date.now() - 200_000 },
    ],
    found: [{ name: "Studio", address: "Studio.local:47651" }],
    pairing,
  };
}
