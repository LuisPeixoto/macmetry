// Demo apps and startup items for the interface in a plain browser.

import type { InstalledApp, Leftover, StartupItem } from "./types.ts";

const DAY = 86_400_000;
const GB = 1e9;
const MB = 1e6;

const app = (name: string, days: number | null, arch: InstalledApp["arch"], extra: Partial<InstalledApp> = {}): InstalledApp => ({
  name, path: `/Applications/${name}.app`, bundle_id: `com.example.${name.toLowerCase().replace(/\s/g, "")}`, version: "1.0", arch,
  last_used_ms: days === null ? null : Date.now() - days * DAY, keep: null, ...extra,
});

export const demoApps = (): InstalledApp[] => [
  app("Docker", 0, "universal"),
  app("Figma", 1, "universal"),
  app("GarageBand", 380, "universal", { bundle_id: "com.apple.garageband10", keep: "apple" }),
  app("OldPlayer", 750, "intel"),
  app("Xcode", 0, "universal", { bundle_id: "com.apple.dt.Xcode", keep: "apple" }),
  app("Zoom", 0, "intel"),
];

export const DEMO_SIZES: Record<string, number> = {
  "/Applications/Docker.app": 2.1 * GB, "/Applications/Figma.app": 540 * MB, "/Applications/GarageBand.app": 3.9 * GB,
  "/Applications/OldPlayer.app": 420 * MB, "/Applications/Xcode.app": 18.2 * GB, "/Applications/Zoom.app": 310 * MB,
};

export function demoLeftovers(path: string): Leftover[] {
  if (!path.includes("OldPlayer")) return [];
  const library = "/Users/you/Library";
  return [
    { path: `${library}/Caches/com.example.oldplayer`, kind: "caches", size: 610 * MB, removable: true, shared: false },
    { path: `${library}/Preferences/com.example.oldplayer.plist`, kind: "preferences", size: MB, removable: true, shared: false },
    { path: `${library}/Application Support/OldPlayer`, kind: "support", size: 279 * MB, removable: true, shared: true },
    { path: "/Library/LaunchDaemons/com.example.oldplayer.plist", kind: "launch_daemon", size: 4096, removable: false, shared: false },
  ];
}

export const demoStartup = (): StartupItem[] => [
  { label: "com.example.docker", name: "Docker", kind: "login_item", file: null, program: null, developer: "Docker Inc", enabled: true, blocked: false, can_toggle: false, memory_bytes: 2 * GB },
  { label: "com.example.dropbox", name: "Dropbox", kind: "agent", file: "/Users/you/Library/LaunchAgents/com.example.dropbox.plist", program: "/opt/dropbox", developer: "Dropbox, Inc.", enabled: true, blocked: false, can_toggle: true, memory_bytes: 380 * MB },
  { label: "com.example.oldplayer.updater", name: "OldPlayer Updater", kind: "daemon", file: "/Library/LaunchDaemons/com.example.oldplayer.plist", program: "/opt/oldplayer", developer: null, enabled: true, blocked: false, can_toggle: false, memory_bytes: 60 * MB },
  { label: "com.example.zoom", name: "Zoom", kind: "agent", file: "/Users/you/Library/LaunchAgents/com.example.zoom.plist", program: "/opt/zoom", developer: "Zoom Video", enabled: false, blocked: true, can_toggle: false, memory_bytes: null },
];
