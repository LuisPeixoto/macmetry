// A stand-in for the Rust side, used when the page runs in a plain browser (design work, screenshots, tests). It makes
// believable readings for two kinds of Mac, so every card can be seen with and without the hardware it needs.

import { METRICS, metricValue } from "./metrics.ts";
import { demoFleetStatus } from "./mock-fleet.ts";
import { DEMO_SIZES, demoApps, demoLeftovers, demoStartup } from "./mock-apps.ts";
import type {
  AlertEvent, AppInfo, Capabilities, ChargeState, HistoryStats, InterfaceKind, LivePoint, ProcessSample, Series, Settings,
  AppGrowth, AppPoint, HeatColumn, DiskSummary, Display, GpuProcess, QuitPlan, QuitSent, Signer, Snapshot, SystemInfo, DriveReport, DayEnergy, AppEnergy, KeepingAwake, BatteryDay, Drain, Diagnosis, Happening, AppAt, PeriodStats, Forecast, AppPlan, InstalledApp, StartupItem, FleetStatus, ExportersStatus } from "./types.ts";
import { appStep } from "./app.ts";
import { defaultSettings } from "./defaults.ts";

export type Profile = "intel" | "m3";

const GB = 1024 ** 3;
const MB = 1024 ** 2;

const PROFILES: Record<Profile, { system: SystemInfo; capabilities: Capabilities }> = {
  intel: {
    system: {
      model: "MacPro7,1", chip: "Intel Xeon W-3235 @ 3.30GHz", arch: "x86_64", os_version: "26.2", os_build: "25C56",
      physical_cores: 12, logical_cores: 24, performance_cores: null, efficiency_cores: null, memory_bytes: 96 * GB,
      boot_time_ms: Date.now() - 9 * 86400_000,
    },
    capabilities: { cpu: true, memory: true, disks: true, network: true, gpu: true, temperatures: true, fans: true, power: true, battery: false, thermal_pressure: true, processes: true },
  },
  m3: {
    system: {
      model: "Mac15,6", chip: "Apple M3 Pro", arch: "arm64", os_version: "15.2", os_build: "24C101",
      physical_cores: 11, logical_cores: 11, performance_cores: 5, efficiency_cores: 6, memory_bytes: 18 * GB,
      boot_time_ms: Date.now() - 3 * 86400_000,
    },
    capabilities: { cpu: true, memory: true, disks: true, network: true, gpu: true, temperatures: true, fans: true, power: true, battery: true, thermal_pressure: true, processes: true },
  },
};

/** A repeatable pseudo-random number in [0, 1) for a time and a salt, so a chart redrawn later looks the same. */
function noise(t: number, salt: number): number {
  let x = (Math.floor(t / 1000) * 374761393 + salt * 668265263) | 0;
  x = Math.imul(x ^ (x >>> 13), 1274126177);
  return ((x ^ (x >>> 16)) >>> 0) / 4294967296;
}
const wave = (t: number, period: number, phase = 0) => Math.sin((t / 1000 / period) * Math.PI * 2 + phase);
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

const APPS = [
  ["Xcode", 14, 3200], ["Google Chrome", 9, 1400], ["Google Chrome Helper (Renderer)", 7, 880], ["Slack", 4, 640],
  ["WindowServer", 6, 410], ["Code Helper (Renderer)", 5, 760], ["node", 11, 520], ["Spotify", 3, 380], ["Figma", 4, 920],
  ["Finder", 1, 190], ["kernel_task", 3, 1900], ["Terminal", 2, 150], ["mds_stores", 2, 300], ["Docker Desktop", 5, 2100],
  ["Mail", 1, 410], ["Safari", 3, 980], ["Notes", 0.5, 160], ["backupd", 0.6, 80], ["coreaudiod", 0.8, 40], ["Music", 1, 330],
] as const;

/** The app each demo process belongs to, its parent, and figures that grow with its place in the list. */
const HELPERS: Record<string, [app: string, parent: number]> = {
  "Google Chrome Helper (Renderer)": ["Google Chrome", 1],
  "Code Helper (Renderer)": ["Visual Studio Code", 12],
  "Docker Desktop": ["Docker", -1],
};
const COMMAND_LINE = ["node", "WindowServer", "kernel_task", "mds_stores", "backupd", "coreaudiod"];

function details(name: string, i: number, t: number, m3: boolean, memory: number) {
  const helper = HELPERS[name];
  const app = helper?.[0] ?? (COMMAND_LINE.includes(name) ? null : name);
  return {
    ppid: helper && helper[1] >= 0 ? 300 + helper[1] * 37 : 1,
    started_ms: Math.floor(t / 3600_000 - 1 - i * 7) * 3600_000,
    cpu_time_ms: (20 - i) * 421_000,
    peak_memory_bytes: Math.round(memory * (1.1 + (i % 4) * 0.2)),
    wakeups_per_s: (i * 37) % 420,
    // Only Apple silicon counts the energy of each process.
    power_w: m3 ? Math.round((6 / (i + 1)) * 100) / 100 : null,
    translated: m3 ? name === "Spotify" : null,
    app,
    path: app ? `/Applications/${app}.app/Contents/MacOS/${name}` : `/usr/libexec/${name}`,
  };
}

export function snapshotAt(profile: Profile, t: number): Snapshot {
  const { system, capabilities: caps } = PROFILES[profile];
  const m3 = profile === "m3";
  const load = clamp(26 + 18 * wave(t, 40) + 10 * wave(t, 9, 1) + 14 * noise(t, 1), 2, 98);
  const nCores = system.logical_cores;
  const cores = Array.from({ length: nCores }, (_, i) => {
    const kind = m3 ? (i < 6 ? "efficiency" : "performance") : "unknown";
    const bias = m3 && kind === "efficiency" ? -0.45 : 0.1;
    return { index: i, kind: kind as "efficiency" | "performance" | "unknown", usage_pct: clamp(load * (1 + bias) + (noise(t, 20 + i) - 0.5) * 55, 0, 100), frequency_mhz: m3 ? (kind === "efficiency" ? 1100 + 800 * noise(t, 40 + i) : 1500 + 2700 * (load / 100)) : null };
  });
  const memUsed = system.memory_bytes * clamp(0.58 + 0.04 * wave(t, 120) + 0.01 * noise(t, 3), 0, 1);
  const hot = 49 + load * 0.26 + 2.5 * wave(t, 25);
  // It drains through the day, from full enough in the morning.
  const day = new Date(t);
  const charge = 92 - (day.getHours() + day.getMinutes() / 60 + day.getSeconds() / 3600) * 2.4;
  const power = m3 ? 2.2 + load * 0.2 + 1.5 * noise(t, 5) : 28 + load * 1.1 + 6 * noise(t, 5);
  const iface = (name: string, kind: InterfaceKind, rx: number, tx: number) => ({
    name, kind, up: true, rx_bps: rx, tx_bps: tx, rx_packets_ps: rx / 900, tx_packets_ps: tx / 1100, rx_errors: 0, tx_errors: 0,
    rx_total: 41 * GB + (t / 1000 % 86400) * 1500, tx_total: 6 * GB + (t / 1000 % 86400) * 300, addresses: [],
  });
  const burst = Math.max(0, wave(t, 31) - 0.2) * 6.5 * MB * (0.4 + noise(t, 8));
  const procs: ProcessSample[] = APPS.map(([name, cpu, memMb], i) => ({
    pid: 300 + i * 37, name, user: name === "WindowServer" || name === "kernel_task" ? "_windowserver" : "luis",
    cpu_pct: Math.max(0, cpu * (0.5 + noise(t, 60 + i) + 0.35 * wave(t, 17 + i))), memory_bytes: memMb * MB * (0.97 + 0.06 * noise(t, 90 + i)),
    threads: 4 + (i * 7) % 40, disk_read_bps: noise(t, 120 + i) > 0.8 ? 2 * MB * noise(t, 140 + i) : 0, disk_write_bps: noise(t, 160 + i) > 0.85 ? MB * noise(t, 180 + i) : 0,
    ...details(name, i, t, m3, memMb * MB),
  })).sort((a, b) => b.cpu_pct - a.cpu_pct);

  const state: ChargeState = "discharging";
  return {
    timestamp_ms: t, elapsed_ms: 1000, thermal_pressure: hot > 82 ? "moderate" : "nominal",
    cpu: {
      total_pct: load, user_pct: load * 0.68, system_pct: load * 0.32, idle_pct: 100 - load, cores,
      clusters: m3 ? [{ name: "Efficiency", usage_pct: load * 0.55, frequency_mhz: 1400 }, { name: "Performance", usage_pct: load * 1.1, frequency_mhz: 2400 + 1600 * (load / 100) }] : [],
      load_average: [load / 10, load / 11, load / 12], frequency_mhz: m3 ? 1900 + 1500 * (load / 100) : 3300, frequency_is_measured: m3,
    },
    memory: {
      total: system.memory_bytes, used: memUsed, app: memUsed * 0.55, wired: memUsed * 0.2, compressed: memUsed * 0.25, cached: system.memory_bytes * 0.18,
      free: system.memory_bytes * 0.08, swap_total: 4 * GB, swap_used: m3 ? 1.3 * GB : 0.2 * GB, pressure: "normal", page_ins_per_s: 12 * noise(t, 12), page_outs_per_s: 3 * noise(t, 13),
      compressed_original: memUsed * 0.25 * 2.8, compressions_per_s: 900 * noise(t, 14), decompressions_per_s: 400 * noise(t, 15),
      swap_in_bps: 2 * MB * noise(t, 16), swap_out_bps: MB * noise(t, 17),
    },
    disks: {
      volumes: [
        { name: m3 ? "Macintosh HD" : "MACOS", mount_point: "/", fs_type: "apfs", total: 994 * GB, free: 412 * GB },
        ...(m3 ? [] : [{ name: "SSD512", mount_point: "/Volumes/SSD512", fs_type: "apfs", total: 512 * GB, free: 58 * GB }]),
      ],
      io: [{ name: "disk0", read_bps: 40 * MB * Math.max(0, wave(t, 27)) * noise(t, 14), write_bps: 18 * MB * Math.max(0, wave(t, 19, 2)) * noise(t, 15), read_ops: 300 * noise(t, 16), write_ops: 120 * noise(t, 17), read_latency_ms: 0.2 + noise(t, 18), write_latency_ms: 0.3 + noise(t, 19), queue_depth: 2 * noise(t, 20) }],
    },
    network: { interfaces: [iface(m3 ? "en0" : "en0", m3 ? "wifi" : "ethernet", 0.3 * MB + burst, 0.08 * MB + burst * 0.15), iface("lo0", "loopback", 4000, 4000), iface("utun3", "virtual", 0, 0)] },
    gpus: [m3
      ? { name: "Apple M3 Pro (14 cores)", utilization_pct: clamp(load * 0.5 + 8 * noise(t, 18), 0, 100), memory_used: 2.1 * GB, memory_total: null, core_clock_mhz: 700 + 600 * (load / 100), memory_clock_mhz: null, temperature_c: null, power_w: 0.8 + 3 * (load / 100), fan_rpm: null, renderer_pct: load * 0.4, tiler_pct: load * 0.25 }
      : { name: "AMD Radeon RX 6600 XT", utilization_pct: clamp(load * 0.3 + 5 * noise(t, 18), 0, 100), memory_used: 2.9 * GB, memory_total: 8 * GB, core_clock_mhz: 111 + 1900 * (load / 100) ** 2, memory_clock_mhz: 1990, temperature_c: 48 + load * 0.3, power_w: 14 + load * 0.5, fan_rpm: 683, renderer_pct: null, tiler_pct: null }],
    sensors: caps.temperatures ? {
      voltages: m3 ? [] : [{ key: "VC0C", label: "CPU core", value: 1.12 }], currents: [],
      temperatures: m3
        ? [
          { key: "Tp01", label: "CPU performance core 1", kind: "cpu", celsius: hot + 3 }, { key: "Tp05", label: "CPU performance core 2", kind: "cpu", celsius: hot + 1 },
          { key: "Tp09", label: "CPU performance core 3", kind: "cpu", celsius: hot }, { key: "Te05", label: "CPU efficiency core 1", kind: "cpu", celsius: hot - 6 },
          { key: "Tg0f", label: "GPU cluster 1", kind: "gpu", celsius: hot - 3 }, { key: "NAND CH0 temp", label: "NAND CH0 temp", kind: "storage", celsius: 34 + 4 * wave(t, 90) },
          { key: "gas gauge battery", label: "gas gauge battery", kind: "battery", celsius: 31 + wave(t, 200) },
        ]
        : [
          { key: "TC0P", label: "CPU proximity", kind: "cpu", celsius: hot }, { key: "TC0D", label: "CPU die", kind: "cpu", celsius: hot + 2 },
          ...Array.from({ length: 12 }, (_, i) => ({ key: `TC${i}C`, label: `CPU core ${i + 1}`, kind: "cpu" as const, celsius: hot - 3 + 5 * noise(t, 200 + i) })),
        ],
      fans: m3 ? [{ index: 0, label: "Fan 1", rpm: 1180 + load * 22, min_rpm: 1200, max_rpm: 5779 }, { index: 1, label: "Fan 2", rpm: 1210 + load * 22, min_rpm: 1200, max_rpm: 6241 }]
        : [{ index: 0, label: "Fan 1", rpm: 1100 + load * 14, min_rpm: null, max_rpm: 3315 }, { index: 1, label: "Fan 2", rpm: 0, min_rpm: null, max_rpm: 3315 }, { index: 2, label: "Fan 3", rpm: 0, min_rpm: null, max_rpm: 3315 }, { index: 3, label: "Fan 4", rpm: 0, min_rpm: null, max_rpm: 3315 }, { index: 4, label: "Fan 5", rpm: 1000 + load * 11, min_rpm: null, max_rpm: 3315 }],
    } : null,
    power: m3
      ? { cpu_w: power, gpu_w: 0.8 + 3 * (load / 100), ane_w: 0.05 * noise(t, 22), dram_w: 0.9 + 0.8 * noise(t, 23), system_w: power + 5.5, parts_w: power + 1.7 + 3 * (load / 100) }
      : { cpu_w: power, gpu_w: 21 + 40 * (load / 100), ane_w: null, dram_w: null, system_w: null, parts_w: power + 21 + 40 * (load / 100) },
    display_on: caps.battery ? true : null,
    battery: caps.battery ? { percent: charge, state, on_ac_power: false, health_pct: 94, capacity_mah: 6120, design_mah: 6500, cell_voltages_v: [4.19, 4.2, 4.17].map((v) => v - (80 - charge) * 0.004), cycle_count: 187, temperature_c: 31 + wave(t, 200), voltage_v: 12.1, current_a: -(power + 5.5) / 12.1, power_w: -(power + 5.5), minutes_remaining: Math.round((charge / 100) * 60 * 9), adapter_w: null } : null,
    processes: procs,
  };
}

/** Invented drives, one for each case the Health tab has to show. */
export function mockDrives(profile: Profile): DriveReport[] {
  const today = Math.floor(Date.now() / 86_400_000);
  const history = (days: number, written: number, used: number) =>
    Array.from({ length: days }, (_, i) => ({ day: today - days + 1 + i, written_bytes: written - (days - 1 - i) * 24e9 - ((i * 7) % 11) * 1e9, percentage_used: used, spare_pct: 100, media_errors: 0 }));
  const attr = (key: string, raw: string, id: number | null = null, current: number | null = null, threshold: number | null = null) =>
    ({ id, key, current, worst: current, threshold, raw });
  const nvme: DriveReport = {
    id: "a1", bsd_name: "disk0", model: "Example NVMe 1TB", firmware: "1.0", link: "PCI-Express", internal: true, solid_state: true, size: 1_000_204_886_016,
    volumes: ["Macintosh HD"], status: { kind: "read" }, percentage_used: 7, spare_pct: 100, spare_threshold_pct: 10, temperature_c: 41,
    written_bytes: 38.4e12, read_bytes: 51.2e12, power_on_hours: 5210, power_cycles: 812, unsafe_shutdowns: 14, media_errors: 0,
    reallocated_sectors: null, pending_sectors: null, grade: "good", reasons: [],
    attributes: [attr("critical_warning", "0x00"), attr("temperature_k", "314"), attr("spare", "100%"), attr("percentage_used", "7%"), attr("media_errors", "0")],
    history: history(45, 38.4e12, 7), lifetime: { bytes_per_day: 24e9, days_left: 21_000 },
  };
  if (profile === "m3") return [nvme];
  const empty = { percentage_used: null, spare_pct: null, spare_threshold_pct: null, written_bytes: null, read_bytes: null, reallocated_sectors: null, pending_sectors: null };
  return [
    nvme,
    { ...nvme, id: "a2", bsd_name: "disk1", model: "Example NVMe 256GB", size: 256_060_514_304, volumes: ["Work"], percentage_used: 86, spare_pct: 17, grade: "attention", reasons: ["wear_high", "spare_low"], history: history(3, 25e12, 86), lifetime: null },
    {
      ...nvme, ...empty, id: "a3", bsd_name: "disk2", model: "Example SATA SSD", link: "SATA", volumes: ["Data"], temperature_c: 39, power_on_hours: 13_800, power_cycles: 3880, unsafe_shutdowns: 80, media_errors: 0, reallocated_sectors: 0, pending_sectors: 0,
      attributes: [attr("reallocated", "0", 5, 100, 50), attr("power_on_hours", "13800", 9, 100, 0), attr("unknown", "337086", 241, 100, 0)], history: history(20, 0, 0).map((d) => ({ ...d, written_bytes: null, percentage_used: null })), lifetime: null,
    },
    { ...nvme, ...empty, id: "a4", bsd_name: "disk4", model: "Example USB disk", link: "USB", internal: false, volumes: ["Backup"], status: { kind: "unsupported" }, temperature_c: null, power_on_hours: null, power_cycles: null, unsafe_shutdowns: null, media_errors: null, attributes: [], grade: "unknown", history: [], lifetime: null },
  ];
}

export class MockBackend {
  // The demo has a price, so the screens show what a cost looks like.
  private settings: Settings = { ...defaultSettings(), kwh_price: 0.15, currency: "USD" };
  private listeners = new Set<(s: Snapshot) => void>();
  private alertListeners = new Set<(a: AlertEvent) => void>();
  private timer: ReturnType<typeof setInterval> | null = null;
  constructor(readonly profile: Profile) {}

  private start() {
    if (this.timer) return;
    this.timer = setInterval(() => {
      const s = snapshotAt(this.profile, Date.now());
      this.listeners.forEach((l) => l(s));
    }, this.settings.interval_ms);
  }

  async appInfo(): Promise<AppInfo> {
    const p = PROFILES[this.profile];
    return { version: "0.9.0", system: p.system, capabilities: p.capabilities, metrics: METRICS, data_dir: "~/Library/Application Support/macmetry" };
  }
  async driveHealth() { return mockDrives(this.profile); }
  /** Drawn placeholders for every other process, so both the icon and its fallback are seen. */
  async processIcons(pids: number[]) {
    const square = (hue: number) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><rect x="1" y="1" width="18" height="18" rx="5" fill="hsl(${hue} 60% 52%)"/><circle cx="10" cy="10" r="4" fill="white"/></svg>`)}`;
    return Object.fromEntries(pids.map((pid) => [pid, pid % 2 ? square((pid * 47) % 360) : null]));
  }
  async processSignatures(pids: number[]): Promise<Record<number, Signer | null>> {
    const signers: Signer[] = [{ kind: "apple" }, { kind: "developer", name: "Example Software, Inc." }, { kind: "ad_hoc" }];
    return Object.fromEntries(pids.map((pid) => [pid, signers[pid % 3]]));
  }
  async setAllProcesses() {}
  async diskSummary(): Promise<DiskSummary> {
    const today = Math.floor(Date.now() / 86400_000);
    return {
      purgeable: 41 * GB,
      snapshots: { count: 4, oldest: "2026-12-20", newest: "2026-12-23" },
      days: Array.from({ length: 14 }, (_, i) => ({ day: today - 13 + i, bytes: (8 + 30 * noise(i * 1000, 5)) * GB })),
      apps: [["Docker", 14], ["Xcode", 9], ["Google Chrome", 4], ["mds_stores", 2]].map(([name, gb]) => ({ name: String(name), written_bytes: Number(gb) * GB, read_bytes: GB })),
    };
  }
  async gpuProcesses(): Promise<GpuProcess[]> {
    return [{ pid: 448, name: "WindowServer", pct: 11 }, { pid: 337, name: "Google Chrome", pct: 7 }, { pid: 596, name: "Figma", pct: 4 }];
  }
  async connectedDisplays(): Promise<Display[]> {
    return [
      { name: "Built-in Display", pixels: "3024 x 1964", refresh_hz: 120, connection: "internal", main: true },
      { name: "Demo 27", pixels: "2560 x 1440", refresh_hz: 60, connection: "DisplayPort", main: false },
    ];
  }
  async coreHeat(): Promise<HeatColumn[]> {
    const now = Math.floor(Date.now() / 60_000) * 60_000;
    return Array.from({ length: 60 }, (_, i) => {
      const minute_ms = now - (59 - i) * 60_000;
      const cores = snapshotAt(this.profile, minute_ms).cpu!.cores;
      return { minute_ms, usage: cores.map((c) => c.usage_pct) };
    });
  }
  async appHistory(name: string, fromMs: number, toMs: number, maxPoints: number): Promise<AppPoint[]> {
    const step = appStep(fromMs, toMs, maxPoints);
    const seed = name.length;
    const points: AppPoint[] = [];
    for (let ts = Math.ceil(fromMs / step) * step, i = 0; ts <= toMs; ts += step, i++) {
      const cpu = 4 + 30 * noise(ts, seed) ** 3;
      const memory = (600 + i * 2 + 80 * noise(ts, seed + 1)) * MB;
      points.push({ ts_ms: ts, cpu_avg: cpu, cpu_max: cpu * 1.6, memory_avg: memory, memory_max: Math.round(memory * 1.1), read_bytes: Math.round(noise(ts, 3) * 20 * MB), written_bytes: Math.round(noise(ts, 4) * 40 * MB), energy_j: this.profile === "m3" ? (cpu / 100) * 5 * (step / 1000) : null });
    }
    return points;
  }
  async dailyEnergy(offsetMs: number): Promise<DayEnergy[]> {
    const today = Math.floor((Date.now() + offsetMs) / 86400_000);
    const desktop = this.profile === "intel";
    return Array.from({ length: 20 }, (_, i) => ({ day: today - 19 + i, kwh: (desktop ? 0.9 : 0.22) * (0.6 + 0.8 * noise(i * 1000, 31)), minutes: 600, basis: desktop ? "parts" as const : "system" as const }));
  }
  async appEnergy(): Promise<AppEnergy[]> {
    if (this.profile === "intel") return [];
    return [["Docker", 61_000], ["Google Chrome", 27_000], ["zoom.us", 18_000], ["Xcode", 9_000]].map(([name, joules]) => ({ name: String(name), energy_j: Number(joules), seconds: 14_400 }));
  }
  async keepingAwake(): Promise<KeepingAwake[]> {
    const ago = (minutes: number) => Date.now() - minutes * 60_000;
    return [
      { app: "Docker", is_app: true, pid: 411, kinds: ["system"], since_ms: ago(220), reason: "Containers are running" },
      { app: "zoom.us", is_app: true, pid: 523, kinds: ["system", "display"], since_ms: ago(22), reason: "Meeting in progress" },
    ];
  }
  async forecasts(): Promise<Forecast[]> {
    if (this.profile === "intel") return [];
    return [{ kind: "disk_full", days: 74, from_days: 21 }, { kind: "battery_worn", days: 640, from_days: 365 }];
  }
  async exportReport(): Promise<string | null> { return "~/Downloads/macmetry-report.html"; }
  async compare(days: number): Promise<PeriodStats[]> {
    const span = days * 86400_000;
    const now = Date.now();
    const laptop = this.profile === "m3";
    const side = (from: number, cpu: number, memory: number, watts: number, drain: number, crashes: number): PeriodStats => ({
      from_ms: from, to_ms: from + span, minutes: days * 600, cpu_pct: cpu, memory_pct: memory, power_w: watts,
      drain_pct_per_hour: laptop ? drain : null, crashes, panics: 0,
    });
    return [side(now - 2 * span, 17, 58, laptop ? 11 : 96, 9.5, 0), side(now - span, 24, 66, laptop ? 14 : 104, 11.2, 2)];
  }
  async timeline(fromMs: number, toMs: number): Promise<Happening[]> {
    const ago = (hours: number) => Date.now() - hours * 3600_000;
    const at = (hours: number, kind: Happening["kind"], more: Partial<Happening> = {}): Happening =>
      ({ ts_ms: ago(hours), kind, subject: null, app: null, value: null, ...more });
    const laptop = this.profile === "m3";
    return [
      at(52, "restart"),
      at(30, "crash", { app: "Figma" }),
      at(21, "sleep", { value: 7 * 3600 }),
      ...(laptop ? [at(9, "charger_out"), at(5.5, "charger_in", { value: 70 })] : []),
      at(4, "thermal_start"),
      at(3.8, "thermal_end"),
      at(3.9, "spike", { app: "Docker", value: 95 }),
      at(2, "alert_fired", { subject: "memory_critical", app: "Docker", value: 1 }),
      at(1.5, "alert_resolved", { subject: "memory_critical", value: 0 }),
      at(0.7, "spike", { app: "Xcode", value: 88 }),
    ].filter((h) => h.ts_ms >= fromMs && h.ts_ms <= toMs).sort((a, b) => a.ts_ms - b.ts_ms);
  }
  async appsAt(_tsMs: number, measure: "cpu" | "memory"): Promise<AppAt[]> {
    const rows: [string, number, number][] = [["Docker", 71, 9.1 * GB], ["Xcode", 14, 3.2 * GB], ["Google Chrome", 6, 2.4 * GB]];
    if (measure === "memory") rows.sort((a, b) => b[2] - a[2]);
    return rows.map(([name, cpu_pct, memory_bytes]) => ({ name, cpu_pct, memory_bytes, read_bytes: 0, written_bytes: 0 }));
  }
  async diagnose(): Promise<Diagnosis> {
    // The Intel Mac is the quiet one, so both answers can be seen.
    if (this.profile === "intel") {
      return { findings: [], learning: false, evidence: [{ metric: "cpu.total", now: 9, normal: 11 }, { metric: "memory.used_pct", now: 34, normal: 36 }, { metric: "temp.max", now: 52, normal: 50 }] };
    }
    // The evidence is the demo reading itself, so it agrees with the gauges.
    const now = snapshotAt(this.profile, Date.now());
    const seen = (metric: string, share: number | null) => {
      const value = metricValue(metric, now) ?? 0;
      return { metric, now: value, normal: share === null ? null : value * share };
    };
    return {
      findings: [
        { code: "app_memory_unusual", severity: "warning", app: "Docker", value: 9.1 * GB, normal: 3 * GB },
        { code: "app_cpu_unusual", severity: "warning", app: "Google Chrome", value: 140, normal: 22 },
      ],
      learning: false,
      evidence: [seen("cpu.total", 0.6), seen("memory.used_pct", 0.75), seen("memory.pressure", null), seen("memory.swap_used", 0.4), seen("temp.max", 0.85), seen("disk.free_pct", null)],
    };
  }
  async usual(metric: string, times: number[]): Promise<(number | null)[]> {
    return times.map((t) => (metric === "cpu.total" ? 17 + 5 * Math.sin(t / 1_800_000) : null));
  }
  async batteryHistory(): Promise<BatteryDay[]> {
    if (this.profile === "intel") return [];
    const today = Math.floor(Date.now() / 86400_000);
    return Array.from({ length: 365 }, (_, i) => ({ day: today - 364 + i, health_pct: Math.round((99 - (i / 364) * 5) * 10) / 10, capacity_mah: Math.round(6500 * (0.99 - (i / 364) * 0.05)), cycles: 40 + Math.round(i * 0.4) }));
  }
  async batteryDrain(): Promise<Drain> {
    if (this.profile === "intel") return { screen_on_pct_per_hour: null, asleep_pct_per_hour: null, on_battery_since_ms: null };
    return { screen_on_pct_per_hour: 11, asleep_pct_per_hour: 0.6, on_battery_since_ms: Date.now() - 95 * 60_000 };
  }
  async appGrowth(): Promise<AppGrowth[]> {
    return [{ name: "Docker", growth_bytes: 900 * MB, memory_bytes: 2 * GB }];
  }
  async quitPlan(pids: number[], force: boolean): Promise<QuitPlan> {
    return { token: "demo", force, targets: pids.map((pid) => ({ pid, name: `pid ${pid}`, app: false })), refused: [] };
  }
  async quitExecute(): Promise<QuitSent[]> { return []; }
  async latest() { return snapshotAt(this.profile, Date.now()); }
  async recent(count: number): Promise<LivePoint[]> {
    const now = Date.now();
    return Array.from({ length: Math.min(count, 600) }, (_, i) => {
      const ts = now - (Math.min(count, 600) - i) * 1000;
      const s = snapshotAt(this.profile, ts);
      return { ts, v: METRICS.map((m) => metricValue(m.key, s)) };
    });
  }
  async queryHistory(metrics: string[], fromMs: number, toMs: number, maxPoints: number): Promise<Series[]> {
    const step = Math.max(1000, Math.ceil((toMs - fromMs) / Math.max(2, maxPoints) / 1000) * 1000);
    return metrics.map((metric) => {
      const points = [];
      for (let ts = fromMs - (fromMs % step); ts <= toMs; ts += step) {
        const probe = (k: number) => metricValue(metric, snapshotAt(this.profile, ts + k * (step / 4)));
        const samples = [0, 1, 2, 3].map(probe).filter((v): v is number => v !== null);
        if (!samples.length) continue;
        points.push({ ts_ms: ts, avg: samples.reduce((a, b) => a + b, 0) / samples.length, min: Math.min(...samples), max: Math.max(...samples) });
      }
      return { metric, resolution_ms: step, points };
    });
  }
  async historyStats(): Promise<HistoryStats> {
    const now = Date.now();
    return { raw_rows: 86_400, minute_rows: 43_200, oldest_ms: now - 30 * 86400_000, newest_ms: now, file_bytes: 38 * MB };
  }
  async clearHistory() {}
  async clearApps() {}
  async networkApps() {
    const wave = 1 + Math.sin(Date.now() / 4000) / 3;
    const app = (name: string, rx: number, tx: number, connections: number) => ({ name, is_app: true, rx_bps: rx * MB * wave, tx_bps: tx * MB * wave, connections });
    return [app("Zoom", 2.4, 0.31, 6), app("Docker", 1.2, 0.06, 3), app("Google Chrome", 0.18, 0.03, 42), app("Spotify", 0, 0, 2)];
  }
  async stopNetwork() {}
  async networkConnections(name: string) {
    return [{ protocol: "TCP", address: "203.0.113.10", port: 443 }, { protocol: "UDP", address: "2001:db8::5", port: 3478 }].slice(0, name ? 2 : 0);
  }
  async networkUsage() {
    const today = Math.floor(Date.now() / 86400_000);
    const app = (name: string, day: number, month: number) => ({ name, is_app: true, today_rx: day * 1e9, today_tx: day * 1e8, month_rx: month * 1e9, month_tx: month * 1e8 });
    return { since_day: today - 6, month_day: today - 23, apps: [app("Google Chrome", 1.1, 46), app("Docker", 1.6, 31), app("Zoom", 1, 8), app("Dropbox", 0.3, 11), app("Spotify", 0.17, 5)] };
  }
  async peripherals() {
    const usb = (id: number, name: string, speed_mbps: number, supports_mbps: number | null, parent: number | null = null, hub = false) => ({ id, name, vendor: null, speed_mbps, supports_mbps, hub, parent });
    const m3 = this.profile === "m3";
    return {
      usb: [usb(1, "USB2.0 Hub", 480, null, null, true), usb(2, "External SSD", 480, 10000, 1), usb(3, "Camera", 480, null, 1), usb(4, "Keyboard", 12, null)],
      thunderbolt: m3 ? [{ name: "Studio Display", vendor: "Apple" }] : [],
      accessories: m3 ? [{ name: "Headphones", percent: null, left: 82, right: 79, case: 45 }, { name: "Magic Mouse", percent: 31, left: null, right: null, case: null }] : [],
      slow: [{ name: "External SSD", speed_mbps: 480, supports_mbps: 10000, hub: "USB2.0 Hub" }],
    };
  }
  async networkLink() {
    const wifi = this.profile === "m3";
    return {
      interface: "en0", kind: wifi ? "wifi" as const : "ethernet" as const, link_bps: wifi ? 866e6 : 1e9, router: "192.168.0.1", dns: ["1.1.1.1", "8.8.8.8"], vpn: wifi ? ["utun4"] : [],
      wifi: wifi ? { rssi_dbm: -58, noise_dbm: -92, channel: 149, band_ghz: 5, width_mhz: 80, rate_mbps: 780 } : null,
    };
  }
  async networkLatency() { return this.settings.network_probe ? { router_ms: 3.1, dns_ms: 9.4 } : null; }
  async exportHistory(): Promise<string | null> { return "~/Downloads/macmetry-history.csv"; }
  async getSettings() { return this.settings; }
  async setSettings(s: Settings) { this.settings = s; return s; }
  private unlocked = false;
  private unlockListeners = new Set<(unlocked: boolean) => void>();
  async widgetsMove(unlocked: boolean) { this.unlocked = unlocked; this.unlockListeners.forEach((f) => f(unlocked)); }
  async widgetsUnlocked() { return this.unlocked; }
  async onWidgetsUnlocked(cb: (unlocked: boolean) => void) { this.unlockListeners.add(cb); return () => { this.unlockListeners.delete(cb); }; }
  async onSettings() { return () => {}; }
  private asked: string | null = null;
  private askListeners = new Set<() => void>();
  async quitAsk(name: string) {
    if (this.asked) return false;
    this.asked = name;
    this.askListeners.forEach((f) => f());
    return true;
  }
  async quitAsked() { return this.asked === null ? null : { app: this.asked }; }
  async quitAnswered() { this.asked = null; }
  async onQuitAsked(cb: () => void) { this.askListeners.add(cb); return () => { this.askListeners.delete(cb); }; }
  private apps: InstalledApp[] = demoApps();
  private items: StartupItem[] = demoStartup();
  async appsInstalled() { return this.apps; }
  async appsSize(path: string) { return DEMO_SIZES[path] ?? null; }
  async appsLeftovers(path: string) { return demoLeftovers(path); }
  async appsPlan(path: string, chosen: string[]): Promise<AppPlan> {
    const app = this.apps.find((a) => a.path === path);
    if (!app || app.keep) return { running: false, keep: app?.keep ?? null, plan: null };
    if (app.name === "Docker") return { running: true, keep: null, plan: null };
    const items = [{ path, folder: true, size: DEMO_SIZES[path] ?? 0, items: 1200 }, ...demoLeftovers(path).filter((l) => chosen.includes(l.path)).map((l) => ({ path: l.path, folder: true, size: l.size ?? 0, items: 40 }))];
    return { running: false, keep: null, plan: { token: path, items, size: items.reduce((a, i) => a + i.size, 0), count: items.reduce((a, i) => a + i.items, 0), refused: [] } };
  }
  async appsExecute(token: string) {
    this.apps = this.apps.filter((a) => a.path !== token);
    return [{ path: token, error: null, refusal: null, size: 0 }];
  }
  async startupList() { return this.items; }
  async startupSet(label: string, enabled: boolean) { this.items = this.items.map((i) => (i.label === label ? { ...i, enabled } : i)); }
  async startupOpenSettings() {}
  async fleetStatus(): Promise<FleetStatus> { return this.fleet(this.settings.fleet_enabled || this.demoFleet); }
  private demoFleet = typeof location !== "undefined" && new URLSearchParams(location.search).has("fleet");
  private pairing: FleetStatus["pairing"] = { state: "closed" };
  private unpaired = new Set<string>();
  private fleet(enabled: boolean): FleetStatus {
    const status = demoFleetStatus(enabled, this.pairing);
    return { ...status, peers: status.peers.filter((p) => !this.unpaired.has(p.key)) };
  }
  async fleetPairOpen() { this.pairing = { state: "waiting" }; }
  async fleetPairWith() { this.pairing = { state: "code", code: "482913", name: "Mac mini" }; }
  async fleetPairDecide(accept: boolean) { this.pairing = accept ? { state: "done", name: "Mac mini" } : { state: "closed" }; }
  async fleetPairClose() { this.pairing = { state: "closed" }; }
  async fleetUnpair(key: string) { this.unpaired.add(key); }
  private headerSet = false;
  async fleetExport(format: "csv" | "json") { return `/Users/you/Downloads/macmetry-macs.${format}`; }
  async exportersStatus(): Promise<ExportersStatus> {
    const s = this.settings;
    return {
      port: s.prometheus_enabled ? 9464 : null, page_error: null, token: s.prometheus_enabled && s.prometheus_network ? "3f9a".repeat(16) : null,
      header_set: this.headerSet, sent_ms: s.otlp_enabled ? Date.now() - 12_000 : null, send_error: null,
    };
  }
  async exportersSetHeader(header: string | null) { this.headerSet = !!header; }
  async compactOpen() {}
  async compactClose() {}
  async alertStatus() { return [] as string[]; }
  private silenced = false;
  async activeAlerts(): Promise<AlertEvent[]> {
    if (this.profile === "intel" || this.silenced) return [];
    return [{ rule_id: "memory_critical", name: "Memory pressure is critical", kind: "fired", message: "Memory pressure is critical", value: 2, at_ms: Date.now() - 4 * 60_000, app: "Docker" }];
  }
  async silenceAlert() { this.silenced = true; }
  async listShortcuts() { return ["Do Not Disturb", "Close Docker"]; }
  async runAlertShortcut() {}
  async showMainWindow() {}
  async quitApp() {}
  async onSnapshot(cb: (s: Snapshot) => void) { this.listeners.add(cb); this.start(); return () => { this.listeners.delete(cb); }; }
  async onAlert(cb: (a: AlertEvent) => void) { this.alertListeners.add(cb); return () => { this.alertListeners.delete(cb); }; }
}
