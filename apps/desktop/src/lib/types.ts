// The shapes the Rust side sends. They mirror `macmetry-core`'s model one to one (snake_case, as serde writes it).

export type Arch = "x86_64" | "arm64" | "unknown";
export type Unit = "percent" | "bytes" | "bytes_per_second" | "celsius" | "rpm" | "watts" | "level" | "per_second";
export type ThermalPressure = "nominal" | "moderate" | "heavy" | "trapping" | "sleeping";
export type CoreKind = "performance" | "efficiency" | "unknown";
export type MemoryPressure = "normal" | "warning" | "critical";
export type InterfaceKind = "wifi" | "ethernet" | "loopback" | "virtual" | "other";
export type SensorKind = "cpu" | "gpu" | "memory" | "storage" | "battery" | "ambient" | "power" | "other";
export type ChargeState = "charging" | "discharging" | "charged" | "not_charging" | "unknown";

export interface SystemInfo {
  model: string;
  chip: string;
  arch: Arch;
  os_version: string;
  os_build: string;
  physical_cores: number;
  logical_cores: number;
  performance_cores: number | null;
  efficiency_cores: number | null;
  memory_bytes: number;
  boot_time_ms: number;
}

export interface CoreUsage { index: number; kind: CoreKind; usage_pct: number; frequency_mhz: number | null }
export interface ClusterUsage { name: string; usage_pct: number; frequency_mhz: number | null }
export interface CpuUsage {
  total_pct: number;
  user_pct: number;
  system_pct: number;
  idle_pct: number;
  cores: CoreUsage[];
  clusters: ClusterUsage[];
  load_average: [number, number, number];
  frequency_mhz: number | null;
  frequency_is_measured: boolean;
}
export interface Memory {
  total: number;
  used: number;
  app: number;
  wired: number;
  compressed: number;
  cached: number;
  free: number;
  swap_total: number;
  swap_used: number;
  pressure: MemoryPressure;
  page_ins_per_s: number;
  page_outs_per_s: number;
  /** The size the compressed memory had before compression. */
  compressed_original: number;
  compressions_per_s: number;
  decompressions_per_s: number;
  swap_in_bps: number;
  swap_out_bps: number;
}
export interface Volume { name: string; mount_point: string; fs_type: string; total: number; free: number }
export interface DiskIo {
  name: string; read_bps: number; write_bps: number; read_ops: number; write_ops: number;
  read_latency_ms: number | null; write_latency_ms: number | null; queue_depth: number | null;
}
export interface DiskStats { volumes: Volume[]; io: DiskIo[] }
export interface NetInterface {
  name: string;
  kind: InterfaceKind;
  up: boolean;
  rx_bps: number;
  tx_bps: number;
  rx_packets_ps: number;
  tx_packets_ps: number;
  rx_errors: number;
  tx_errors: number;
  rx_total: number;
  tx_total: number;
  addresses: string[];
}
export interface Gpu {
  name: string;
  utilization_pct: number | null;
  memory_used: number | null;
  memory_total: number | null;
  core_clock_mhz: number | null;
  memory_clock_mhz: number | null;
  temperature_c: number | null;
  power_w: number | null;
  fan_rpm: number | null;
  renderer_pct: number | null;
  tiler_pct: number | null;
}
export interface Temperature { key: string; label: string; kind: SensorKind; celsius: number }
export interface Fan { index: number; label: string; rpm: number; min_rpm: number | null; max_rpm: number | null }
export interface Electrical { key: string; label: string; value: number }
export interface Sensors { temperatures: Temperature[]; fans: Fan[]; voltages: Electrical[]; currents: Electrical[]; }
export interface PowerDraw { cpu_w: number | null; gpu_w: number | null; ane_w: number | null; dram_w: number | null; system_w: number | null; parts_w: number | null }
export interface Battery {
  percent: number;
  state: ChargeState;
  on_ac_power: boolean;
  health_pct: number | null;
  /** What a full charge holds now, and held when new. */
  capacity_mah: number | null;
  design_mah: number | null;
  cell_voltages_v: number[];
  cycle_count: number | null;
  temperature_c: number | null;
  voltage_v: number | null;
  current_a: number | null;
  power_w: number | null;
  minutes_remaining: number | null;
  adapter_w: number | null;
}
export interface ProcessSample {
  pid: number;
  name: string;
  user: string;
  cpu_pct: number;
  memory_bytes: number;
  threads: number;
  disk_read_bps: number;
  disk_write_bps: number;
  ppid: number;
  /** When it started, or 0 when unknown. */
  started_ms: number;
  cpu_time_ms: number;
  peak_memory_bytes: number;
  wakeups_per_s: number;
  /** Watts from the kernel's energy counter; `null` where it is not counted. */
  power_w: number | null;
  /** Running under Rosetta; `null` where that does not exist. */
  translated: boolean | null;
  /** The app it belongs to, by name. */
  app: string | null;
  path: string | null;
}

export interface Display { name: string; pixels: string | null; refresh_hz: number | null; connection: string | null; main: boolean }
export interface GpuProcess { pid: number; name: string; pct: number }

export interface DiskSummary {
  purgeable: number | null;
  snapshots: { count: number; oldest: string | null; newest: string | null } | null;
  /** Bytes written per day, counted from 1970-01-01 in the person's time zone. */
  days: { day: number; bytes: number }[];
  apps: { name: string; written_bytes: number; read_bytes: number }[];
}

/** The average use of each core over one minute. */
export interface HeatColumn { minute_ms: number; usage: number[] }

/** One point of what an app used. */
export interface AppPoint {
  ts_ms: number;
  cpu_avg: number;
  cpu_max: number;
  memory_avg: number;
  memory_max: number;
  read_bytes: number;
  written_bytes: number;
  /** Joules; `null` where the Mac does not count energy. */
  energy_j: number | null;
}

/** An app whose memory only climbed. */
export interface AppGrowth { name: string; growth_bytes: number; memory_bytes: number }

export type Refusal = "system" | "itself" | "not_yours" | "not_asked";

/** What quitting would end, and what it will not. */
export interface QuitPlan {
  /** Empty when nothing can be ended. */
  token: string;
  force: boolean;
  targets: { pid: number; name: string; app: boolean }[];
  refused: { pid: number; name: string | null; reason: Refusal }[];
}

/** One process that was asked or forced to quit. */
export interface QuitSent { pid: number; name: string; error: string | null }

/** Who signed a program, as far as the Mac can tell. */
export type Signer = { kind: "apple" | "ad_hoc" | "unverified" | "unsigned" } | { kind: "developer"; name: string };

export interface Snapshot {
  timestamp_ms: number;
  elapsed_ms: number;
  thermal_pressure: ThermalPressure | null;
  cpu: CpuUsage | null;
  memory: Memory | null;
  disks: DiskStats | null;
  network: { interfaces: NetInterface[] } | null;
  gpus: Gpu[];
  sensors: Sensors | null;
  power: PowerDraw | null;
  battery: Battery | null;
  /** Whether the screen is on, on Macs with a battery. */
  display_on?: boolean | null;
  processes: ProcessSample[];
  signals?: { temp_above_usual_c: number | null; unusual_apps: number | null; memory_growth_bytes: number | null; awake_on_battery: number | null } | null;
  drive_health?: { failing: number; worst_used_pct: number | null; lowest_spare_pct: number | null; hottest_c: number | null } | null;
}

export interface Capabilities {
  cpu: boolean;
  memory: boolean;
  disks: boolean;
  network: boolean;
  gpu: boolean;
  temperatures: boolean;
  fans: boolean;
  power: boolean;
  battery: boolean;
  thermal_pressure: boolean;
  processes: boolean;
}

export interface MetricInfo { key: string; label: string; unit: Unit }
export interface AppInfo {
  version: string;
  system: SystemInfo;
  capabilities: Capabilities;
  metrics: MetricInfo[];
  data_dir: string;
}

/// One reading reduced to metric values, in the order of `AppInfo.metrics`.
export interface LivePoint { ts: number; v: (number | null)[] }

export interface Point { ts_ms: number; avg: number; min: number; max: number }
export interface Series { metric: string; resolution_ms: number; points: Point[] }

/** The energy of one day, counted from 1970-01-01 in the person's time zone. */
export interface DayEnergy {
  day: number;
  kwh: number;
  /** How many minutes were recorded; the rest is missing, not zero. */
  minutes: number;
  /** The whole Mac's power, or only the parts that report theirs. */
  basis: "system" | "parts";
}
export interface AppEnergy { name: string; energy_j: number; seconds: number }
export type FindingCode =
  | "memory_pressure" | "swapping" | "cpu_busy" | "throttling" | "disk_almost_full" | "heavy_writes"
  | "app_memory_unusual" | "app_cpu_unusual" | "drive_failing";
export interface Finding { code: FindingCode; severity: "warning" | "serious"; app: string | null; value: number; normal: number | null }
export interface Evidence { metric: string; now: number; normal: number | null }
export interface Diagnosis { findings: Finding[]; evidence: Evidence[]; learning: boolean }

export type HappeningKind =
  | "restart" | "sleep" | "thermal_start" | "thermal_end" | "charger_in" | "charger_out"
  | "alert_fired" | "alert_resolved" | "crash" | "panic" | "spike";
export interface Happening { ts_ms: number; kind: HappeningKind; subject: string | null; app: string | null; value: number | null }
export interface AppAt { name: string; cpu_pct: number; memory_bytes: number; read_bytes: number; written_bytes: number }

export interface PeriodStats {
  from_ms: number; to_ms: number; minutes: number;
  cpu_pct: number | null; memory_pct: number | null; power_w: number | null; drain_pct_per_hour: number | null;
  crashes: number; panics: number;
}

export interface Forecast { kind: "disk_full" | "battery_worn"; days: number; from_days: number }

export interface ReportSection { title: string; rows: [string, string][]; notes: string[] }
export interface Report { lang: string; title: string; subtitle: string; sections: ReportSection[] }

export interface KeepingAwake {
  app: string;
  is_app: boolean;
  pid: number;
  kinds: ("system" | "display")[];
  since_ms: number | null;
  reason: string | null;
}
export interface BatteryDay { day: number; health_pct: number | null; capacity_mah: number | null; cycles: number | null }
export interface Drain { screen_on_pct_per_hour: number | null; asleep_pct_per_hour: number | null; on_battery_since_ms: number | null }

export interface HistoryStats {
  raw_rows: number;
  minute_rows: number;
  oldest_ms: number | null;
  newest_ms: number | null;
  file_bytes: number;
}

export type Comparator = "above" | "below";
export interface Rule {
  /** One of the person's Shortcuts, run when the rule fires. */
  shortcut?: string | null;
  id: string;
  name: string;
  metric: string;
  comparator: Comparator;
  threshold: number;
  for_secs: number;
  cooldown_secs: number;
  enabled: boolean;
}

export interface Settings {
  language: "system" | "en" | "pt-BR";
  theme: "system" | "dark" | "light";
  interval_ms: number;
  record_history: boolean;
  record_apps: boolean;
  network_probe: boolean;
  menu_bar_enabled: boolean;
  menu_bar_items: string[];
  menu_bar_charts: string[];
  menu_bar_split: boolean;
  widgets_enabled: boolean;
  widgets: string[];
  compact_on_top: boolean;
  fleet_enabled: boolean;
  fleet_name: string;
  prometheus_enabled: boolean;
  prometheus_network: boolean;
  otlp_enabled: boolean;
  otlp_endpoint: string;
  hide_dock_icon: boolean;
  keep_running: boolean;
  notifications: boolean;
  remember_scans: boolean;
  kwh_price: number | null;
  currency: string;
  alerts: Rule[];
  presets_version: number;
}

export interface AlertEvent {
  rule_id: string;
  name: string;
  kind: "fired" | "resolved";
  message: string;
  value: number;
  at_ms: number;
  /** The app behind it, when one can be named. */
  app?: string | null;
}

export type Grade = "good" | "attention" | "replace" | "unknown";

export interface HealthAttribute { id: number | null; key: string; current: number | null; worst: number | null; threshold: number | null; raw: string }

export interface DriveDay { day: number; written_bytes: number | null; percentage_used: number | null; spare_pct: number | null; media_errors: number | null }

/** One physical drive as the Health tab gets it. A number the drive does not report is `null`. */
export interface DriveReport {
  id: string;
  bsd_name: string;
  model: string;
  firmware: string;
  link: string;
  internal: boolean;
  solid_state: boolean | null;
  size: number;
  volumes: string[];
  status: { kind: "read" | "unsupported" | "failed"; message?: string };
  percentage_used: number | null;
  spare_pct: number | null;
  spare_threshold_pct: number | null;
  temperature_c: number | null;
  written_bytes: number | null;
  read_bytes: number | null;
  power_on_hours: number | null;
  power_cycles: number | null;
  unsafe_shutdowns: number | null;
  media_errors: number | null;
  reallocated_sectors: number | null;
  pending_sectors: number | null;
  attributes: HealthAttribute[];
  grade: Grade;
  reasons: string[];
  history: DriveDay[];
  lifetime: { bytes_per_day: number; days_left: number | null } | null;
}

export interface AppSpeed { name: string; is_app: boolean; rx_bps: number; tx_bps: number; connections: number }
export interface AppNetwork { name: string; is_app: boolean; today_rx: number; today_tx: number; month_rx: number; month_tx: number }
/** Days are counted from the Unix epoch, in the person's own time. */
export interface NetworkUsage { since_day: number | null; month_day: number; apps: AppNetwork[] }
export interface Wifi { rssi_dbm: number; noise_dbm: number | null; channel: number | null; band_ghz: number | null; width_mhz: number | null; rate_mbps: number | null }
export interface NetworkLink { interface: string | null; kind: InterfaceKind | null; link_bps: number | null; router: string | null; dns: string[]; vpn: string[]; wifi: Wifi | null }
export interface Connection { protocol: string; address: string; port: number }
export interface Latency { router_ms: number | null; dns_ms: number | null }

export interface UsbDevice { id: number; name: string; vendor: string | null; speed_mbps: number | null; supports_mbps: number | null; hub: boolean; parent: number | null }
export interface ThunderboltDevice { name: string; vendor: string | null }
export interface Accessory { name: string; percent: number | null; left: number | null; right: number | null; case: number | null }
export interface SlowDevice { name: string; speed_mbps: number; supports_mbps: number; hub: string | null }
export interface Peripherals { usb: UsbDevice[]; thunderbolt: ThunderboltDevice[]; accessories: Accessory[]; slow: SlowDevice[] }

/** A question asked from outside the main window: quit this app, or with no name the one weighing most. */
export interface QuitAsk { app: string | null }

export type AppArch = "universal" | "apple_silicon" | "intel";
export interface InstalledApp {
  name: string;
  path: string;
  bundle_id: string | null;
  version: string | null;
  arch: AppArch | null;
  last_used_ms: number | null;
  /** Why it is not offered for removal. */
  keep: "apple" | "itself" | null;
}
export type LeftoverKind = "caches" | "preferences" | "support" | "container" | "group_container" | "logs" | "saved_state" | "web_data" | "launch_agent" | "launch_daemon";
export interface Leftover {
  path: string;
  kind: LeftoverKind;
  /** `null` when macOS does not let it be measured. */
  size: number | null;
  removable: boolean;
  shared: boolean;
}
export type StartupKind = "login_item" | "agent" | "daemon";
export interface StartupItem {
  label: string;
  name: string;
  kind: StartupKind;
  file: string | null;
  program: string | null;
  developer: string | null;
  enabled: boolean;
  /** Turned off in System Settings. */
  blocked: boolean;
  can_toggle: boolean;
  memory_bytes: number | null;
}

/** `running` or `keep` say why there is no list. */
export interface AppPlan { running: boolean; keep: "apple" | "itself" | null; plan: import("./disk/types.ts").Plan | null }

/** What a paired Mac says about itself. A number it does not have is `null`. */
export interface FleetReport {
  name: string;
  chip: string;
  macos: string;
  cpu_pct: number | null;
  memory_pct: number | null;
  disk_used_pct: number | null;
  temperature_c: number | null;
  energy_today_kwh: number | null;
  drive: "good" | "attention" | "replace" | null;
  alerts: number;
}
export type Pairing =
  | { state: "closed" | "waiting" | "connecting" }
  | { state: "code" | "confirming"; code: string; name: string }
  | { state: "done"; name: string }
  | { state: "failed"; reason: "refused" | "connection" };
export interface FleetStatus {
  enabled: boolean;
  error: string | null;
  address: string | null;
  this: FleetReport | null;
  peers: { key: string; name: string; report: FleetReport | null; seen_ms: number | null }[];
  found: { name: string; address: string }[];
  pairing: Pairing;
}

export interface ExportersStatus {
  /** `null` while the Prometheus page is not being served. */
  port: number | null;
  page_error: string | null;
  /** What Prometheus must show, when the page is open to the network. */
  token: string | null;
  header_set: boolean;
  sent_ms: number | null;
  send_error: string | null;
}
