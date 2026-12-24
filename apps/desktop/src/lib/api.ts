// The one place the interface talks to the outside. In the app it calls the Rust commands; in a plain browser it uses
// the mock, so the interface can be designed and tested without the app. `?mock=m3` or `?mock=intel` picks the Mac.

import { MockBackend, type Profile } from "./mock.ts";
import type { Outcome } from "./disk/types.ts";
import type { AlertEvent, AppInfo, DriveReport, HistoryStats, LivePoint, Series, Settings, Snapshot, AppGrowth, AppPoint, HeatColumn, DiskSummary, Display, GpuProcess, QuitPlan, QuitSent, Signer, DayEnergy, AppEnergy, KeepingAwake, BatteryDay, Drain, Diagnosis, Happening, AppAt, PeriodStats, Forecast, Report, AppSpeed, NetworkUsage, NetworkLink, Connection, Latency, Peripherals, QuitAsk, AppPlan, InstalledApp, Leftover, StartupItem, FleetStatus, ExportersStatus } from "./types.ts";

export interface Backend {
  appInfo(): Promise<AppInfo>;
  latest(): Promise<Snapshot | null>;
  recent(count: number): Promise<LivePoint[]>;
  queryHistory(metrics: string[], fromMs: number, toMs: number, maxPoints: number): Promise<Series[]>;
  historyStats(): Promise<HistoryStats>;
  clearHistory(): Promise<void>;
  /** Forgets what each app used, keeping the rest of the history. */
  clearApps(): Promise<void>;
  /** Asks where to save, then writes the file. The path, or `null` when the person cancelled. */
  exportHistory(metrics: string[], fromMs: number, toMs: number, format: "csv" | "json", includeRange: boolean): Promise<string | null>;
  getSettings(): Promise<Settings>;
  setSettings(settings: Settings): Promise<Settings>;
  alertStatus(): Promise<string[]>;
  /** The alerts that are on now, oldest first. */
  activeAlerts(): Promise<AlertEvent[]>;
  /** The names of the person's Shortcuts. */
  listShortcuts(): Promise<string[]>;
  /** Runs the Shortcut a saved rule names. */
  runAlertShortcut(ruleId: string): Promise<void>;
  /** Keeps a rule quiet for an hour. */
  silenceAlert(ruleId: string): Promise<void>;
  /** The health of each physical drive, with its recorded days. */
  driveHealth(): Promise<DriveReport[]>;
  /** For each process, its app's icon as a data URL, or `null` when it is not part of an app. */
  processIcons(pids: number[]): Promise<Record<number, string | null>>;
  /** For each process, who signed it, or `null` when that cannot be read. */
  processSignatures(pids: number[]): Promise<Record<number, Signer | null>>;
  /** Asks for every process rather than only the busiest, while a screen that lists them all is open. */
  setAllProcesses(on: boolean): Promise<void>;
  /** Checks the chosen processes; quitting them needs the plan's token. Forcing is only for ones already asked. */
  quitPlan(pids: number[], force: boolean): Promise<QuitPlan>;
  quitExecute(token: string): Promise<QuitSent[]>;
  appHistory(name: string, fromMs: number, toMs: number, maxPoints: number): Promise<AppPoint[]>;
  appGrowth(fromMs: number, toMs: number): Promise<AppGrowth[]>;
  /** The energy of each recorded day. */
  dailyEnergy(offsetMs: number): Promise<DayEnergy[]>;
  /** The apps that used the most energy; empty where the Mac does not count it. */
  appEnergy(fromMs: number, toMs: number): Promise<AppEnergy[]>;
  keepingAwake(): Promise<KeepingAwake[]>;
  /** The last `days` days beside the `days` before them, the earlier first. */
  compare(days: number): Promise<PeriodStats[]>;
  /** Asks where to save the report as HTML. The path, or `null` when the person cancelled. */
  exportReport(report: Report): Promise<string | null>;
  /** When the disk would fill or the battery wear out, where that is clear. */
  forecasts(): Promise<Forecast[]>;
  /** What happened between two times, oldest first. */
  timeline(fromMs: number, toMs: number): Promise<Happening[]>;
  /** Who was heaviest around one moment; empty when apps were not recorded then. */
  appsAt(tsMs: number, measure: "cpu" | "memory"): Promise<AppAt[]>;
  /** Why the Mac may be slow now, worst first. */
  diagnose(): Promise<Diagnosis>;
  /** The usual value of a metric at the time of day of each of `times`; `null` while still learning. */
  usual(metric: string, times: number[]): Promise<(number | null)[]>;
  batteryHistory(): Promise<BatteryDay[]>;
  batteryDrain(): Promise<Drain>;
  coreHeat(): Promise<HeatColumn[]>;
  /** `null` when the driver does not report GPU time per process. */
  gpuProcesses(): Promise<GpuProcess[] | null>;
  connectedDisplays(): Promise<Display[]>;
  diskSummary(offsetMs: number, midnightMs: number): Promise<DiskSummary>;
  /** What each app moves now; empty speeds on the first call of a watch, `null` where macOS cannot say. */
  networkApps(): Promise<AppSpeed[] | null>;
  /** Ends the watch `networkApps` started. */
  stopNetwork(): Promise<void>;
  /** The connections one app has open now. */
  networkConnections(name: string): Promise<Connection[]>;
  networkUsage(): Promise<NetworkUsage>;
  networkLink(): Promise<NetworkLink>;
  /** `null` unless the person turned the probe on. */
  networkLatency(): Promise<Latency | null>;
  /** What is plugged in and how full the accessories' batteries are. */
  peripherals(): Promise<Peripherals>;
  showMainWindow(): Promise<void>;
  quitApp(): Promise<void>;
  /** Lets the desktop widgets be dragged, or locks them again. */
  widgetsMove(unlocked: boolean): Promise<void>;
  widgetsUnlocked(): Promise<boolean>;
  onWidgetsUnlocked(callback: (unlocked: boolean) => void): Promise<() => void>;
  /** The settings were saved, by this window or another. */
  onSettings(callback: (settings: Settings) => void): Promise<() => void>;
  /** Asks in the main window whether to quit an app. `false` when a question is already open there. */
  quitAsk(name: string): Promise<boolean>;
  /** The app still waiting for an answer. */
  quitAsked(): Promise<QuitAsk | null>;
  quitAnswered(): Promise<void>;
  onQuitAsked(callback: () => void): Promise<() => void>;
  fleetStatus(): Promise<FleetStatus>;
  /** Takes one incoming pairing for a while. */
  fleetPairOpen(): Promise<void>;
  fleetPairWith(address: string): Promise<void>;
  /** Whether the two codes are the same. */
  fleetPairDecide(accept: boolean): Promise<void>;
  fleetPairClose(): Promise<void>;
  fleetUnpair(key: string): Promise<void>;
  /** Saves the reports where the person chooses; `null` for all the Macs. `null` back when cancelled. */
  fleetExport(format: "csv" | "json", key: string | null): Promise<string | null>;
  exportersStatus(): Promise<ExportersStatus>;
  /** Keeps the header for the collector at `address`, or forgets it with `null`. It is never read back. */
  exportersSetHeader(header: string | null, address: string): Promise<void>;
  appsInstalled(): Promise<InstalledApp[]>;
  appsSize(path: string): Promise<number | null>;
  appsLeftovers(path: string): Promise<Leftover[]>;
  /** A list to confirm for the app and the chosen leftovers, or why there is none. */
  appsPlan(path: string, chosen: string[]): Promise<AppPlan>;
  /** Moves what the confirmed list holds to the Trash. */
  appsExecute(token: string): Promise<Outcome[]>;
  startupList(): Promise<StartupItem[]>;
  startupSet(label: string, enabled: boolean): Promise<void>;
  startupOpenSettings(): Promise<void>;
  compactOpen(): Promise<void>;
  compactClose(): Promise<void>;
  onSnapshot(callback: (snapshot: Snapshot) => void): Promise<() => void>;
  onAlert(callback: (alert: AlertEvent) => void): Promise<() => void>;
}

export const inApp = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function tauriBackend(): Promise<Backend> {
  const { invoke } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  const { getCurrentWebviewWindow } = await import("@tauri-apps/api/webviewWindow");
  return {
    appInfo: () => invoke("app_info"),
    latest: () => invoke("latest"),
    recent: (count) => invoke("recent", { count }),
    queryHistory: (metrics, fromMs, toMs, maxPoints) => invoke("query_history", { metrics, fromMs, toMs, maxPoints }),
    historyStats: () => invoke("history_stats"),
    clearHistory: () => invoke("clear_history"),
    clearApps: () => invoke("clear_apps"),
    exportHistory: (metrics, fromMs, toMs, format, includeRange) => invoke("export_history", { metrics, fromMs, toMs, format, includeRange }),
    getSettings: () => invoke("get_settings"),
    setSettings: (settings) => invoke("set_settings", { settings }),
    alertStatus: () => invoke("alert_status"),
    activeAlerts: () => invoke("active_alerts"),
    silenceAlert: (ruleId) => invoke("silence_alert", { ruleId }),
    listShortcuts: () => invoke("list_shortcuts"),
    runAlertShortcut: (ruleId) => invoke("run_alert_shortcut", { ruleId }),
    driveHealth: () => invoke("drive_health"),
    processIcons: (pids) => invoke("process_icons", { pids }),
    processSignatures: (pids) => invoke("process_signatures", { pids }),
    setAllProcesses: (on) => invoke("set_all_processes", { on }),
    quitPlan: (pids, force) => invoke("quit_plan", { pids, force }),
    quitExecute: (token) => invoke("quit_execute", { token }),
    appHistory: (name, fromMs, toMs, maxPoints) => invoke("app_history", { name, fromMs, toMs, maxPoints }),
    appGrowth: (fromMs, toMs) => invoke("app_growth", { fromMs, toMs }),
    dailyEnergy: (offsetMs) => invoke("daily_energy", { offsetMs }),
    appEnergy: (fromMs, toMs) => invoke("app_energy", { fromMs, toMs }),
    keepingAwake: () => invoke("keeping_awake"),
    diagnose: () => invoke("diagnose"),
    timeline: (fromMs, toMs) => invoke("timeline", { fromMs, toMs }),
    compare: (days) => invoke("compare", { days }),
    forecasts: () => invoke("forecasts"),
    exportReport: (report) => invoke("export_report", { report }),
    appsAt: (tsMs, measure) => invoke("apps_at", { tsMs, measure }),
    usual: (metric, times) => invoke("usual", { metric, times }),
    batteryHistory: () => invoke("battery_history"),
    batteryDrain: () => invoke("battery_drain"),
    coreHeat: () => invoke("core_heat"),
    diskSummary: (offsetMs, midnightMs) => invoke("disk_summary", { offsetMs, midnightMs }),
    gpuProcesses: () => invoke("gpu_processes"),
    connectedDisplays: () => invoke("connected_displays"),
    networkApps: () => invoke("network_apps"),
    stopNetwork: () => invoke("stop_network"),
    networkConnections: (name) => invoke("network_connections", { name }),
    networkUsage: () => invoke("network_usage"),
    networkLink: () => invoke("network_link"),
    networkLatency: () => invoke("network_latency"),
    peripherals: () => invoke("peripherals"),
    showMainWindow: () => invoke("show_main_window"),
    quitApp: () => invoke("quit_app"),
    widgetsMove: (unlocked) => invoke("widgets_move", { unlocked }),
    widgetsUnlocked: () => invoke("widgets_unlocked"),
    onWidgetsUnlocked: (cb) => listen<boolean>("widgets-unlocked", (e) => cb(e.payload)),
    quitAsk: (name) => invoke("quit_ask", { name }),
    quitAsked: () => invoke("quit_asked"),
    quitAnswered: () => invoke("quit_answered"),
    onQuitAsked: (cb) => listen("quit-asked", () => cb()),
    fleetStatus: () => invoke("fleet_status"),
    fleetPairOpen: () => invoke("fleet_pair_open"),
    fleetPairWith: (address) => invoke("fleet_pair_with", { address }),
    fleetPairDecide: (accept) => invoke("fleet_pair_decide", { accept }),
    fleetPairClose: () => invoke("fleet_pair_close"),
    fleetUnpair: (key) => invoke("fleet_unpair", { key }),
    fleetExport: (format, key) => invoke("fleet_export", { format, key }),
    exportersStatus: () => invoke("exporters_status"),
    exportersSetHeader: (header, address) => invoke("exporters_set_header", { header, address }),
    appsInstalled: () => invoke("apps_installed"),
    appsSize: (path) => invoke("apps_size", { path }),
    appsLeftovers: (path) => invoke("apps_leftovers", { path }),
    appsPlan: (path, chosen) => invoke("apps_plan", { path, chosen }),
    appsExecute: (token) => invoke("apps_execute", { token }),
    startupList: () => invoke("startup_list"),
    startupSet: (label, enabled) => invoke("startup_set", { label, enabled }),
    startupOpenSettings: () => invoke("startup_open_settings"),
    compactOpen: () => invoke("compact_open"),
    compactClose: () => invoke("compact_close"),
    onSettings: (cb) => listen<Settings>("settings", (e) => cb(e.payload)),
    // Sent to one window at a time, so it is heard only through the window's own listener.
    onSnapshot: (cb) => getCurrentWebviewWindow().listen<Snapshot>("snapshot", (e) => cb(e.payload)),
    onAlert: (cb) => listen<AlertEvent>("alert", (e) => cb(e.payload)),
  };
}

function mockProfile(): Profile {
  const asked = new URLSearchParams(globalThis.location?.search ?? "").get("mock");
  return asked === "intel" ? "intel" : "m3";
}

let backend: Promise<Backend> | null = null;

/** The backend for this page: the app's commands, or the mock in a browser. Created once. */
export function getBackend(): Promise<Backend> {
  backend ??= inApp ? tauriBackend() : Promise.resolve(new MockBackend(mockProfile()));
  return backend;
}
