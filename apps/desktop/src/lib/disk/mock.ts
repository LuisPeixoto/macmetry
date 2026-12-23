// A pretend disk for a plain browser: design work and screenshots. Nothing here is read from any Mac.

import type { DiskBackend } from "./api.ts";
import type {
  Category, DiskProcess, DuplicateStatus, Entry, FileFilter, FileHit, FolderView, Growth, MapNode, Outcome, Plan, RemoveMode, ScanStatus, Suggestion, TraceStatus,
} from "./types.ts";

const GB = 1e9;
interface Fake { name: string; size: number; category: Category; children?: Fake[] }
const f = (name: string, gb: number, category: Category, children?: Fake[]): Fake => ({ name, size: gb * GB, category, children });

const TREE = f("/", 376, "other", [
  f("Users", 237, "documents", [f("demo", 237, "documents", [
    f("Projects", 84, "developer", [
      f("mobile-app", 44, "developer", [f("target", 27, "caches"), f("ios", 11, "developer"), f("android", 6, "developer")]),
      f("web-shop", 31, "developer", [f("node_modules", 19, "caches"), f(".next", 7, "caches"), f(".git", 5, "developer")]),
      f("others", 9, "developer"),
    ]),
    f("Movies", 62, "video", [f("final-render.mov", 24, "video"), f("event-footage", 31, "video", [f("cam-a.mp4", 18, "video"), f("cam-b.mp4", 13, "video")]), f("captures", 7, "video")]),
    f("Library", 52, "other", [f("Developer", 31, "developer"), f("Caches", 12, "caches"), f("Containers", 9, "apps")]),
    f("Pictures", 22, "photos", [f("Photos Library.photoslibrary", 22, "photos")]),
    f("Downloads", 12, "documents", [f("IDE-installer.dmg", 6, "apps"), f("data-2025.zip", 4, "documents")]),
    f("Documents", 5, "documents"),
  ])]),
  f("Applications", 52, "apps", [f("Xcode.app", 18, "apps"), f("Studio.app", 7, "apps"), f("Editor.app", 9, "apps")]),
  f("private", 29, "system"),
  f("Library", 29, "system", [f("Developer", 19, "developer"), f("Caches", 10, "caches")]),
  f("System", 29, "system"),
]);

export class MockDisk implements DiskBackend {
  private byId: { node: Fake; parent: number | null; path: string }[] = [];
  private scanning = 0;
  private trace = 0;
  private duplicating = 0;

  constructor() {
    const walk = (node: Fake, parent: number | null, path: string) => {
      const id = this.byId.push({ node, parent, path }) - 1;
      node.children?.forEach((c) => walk(c, id, `${path === "/" ? "" : path}/${c.name}`));
    };
    walk(TREE, null, "/");
  }

  private idOf = (node: Fake) => this.byId.findIndex((e) => e.node === node);
  private entry(node: Fake): Entry {
    const id = this.idOf(node);
    const folder = !!node.children;
    return { name: node.name, kind: folder ? "folder" : "file", id: folder ? id : null, path: this.byId[id].path, size: node.size, items: folder ? Math.round(node.size / 1e6) : 1, modified: 1_790_000_000 - id * 86400, category: node.category, cloned: false, dataless: false, denied: node.name === "private" };
  }
  private map(node: Fake, depth: number): MapNode {
    const e = this.entry(node);
    return { name: e.name, path: e.path, id: e.id, kind: e.kind, size: e.size, category: e.category, children: depth ? [...(node.children ?? [])].sort((a, b) => b.size - a.size).map((c) => this.map(c, depth - 1)) : [] };
  }

  async scanStart() { this.scanning = 1; }
  async scanCancel() { this.scanning = 0; }
  async scanStatus(): Promise<ScanStatus> {
    const running = this.scanning > 0 && this.scanning < 4;
    if (this.scanning > 0) this.scanning++;
    const result = running ? null : { root: "/", total: TREE.size, items: 3_686_650, denied: 3, unaccounted: 12 * GB, shared: 0, volume_total: 512 * GB, volume_free: 136 * GB, scanned_at_ms: Date.now() - 120_000, took_ms: 14_000 };
    return { running, root: "/", items: 1_842_310 * Math.max(1, this.scanning - 1), bytes: 107 * GB * Math.max(1, this.scanning - 1), seconds: this.scanning * 5, current: "/Users/demo/Projects/mobile-app/target/debug/deps", error: null, result };
  }
  async chooseFolder() { return "/Users/demo/Projects"; }
  async folder(id: number): Promise<FolderView> {
    const at = this.byId[id] ?? this.byId[0];
    const crumbs = [];
    for (let i: number | null = id; i !== null; i = this.byId[i].parent) crumbs.unshift({ id: i, name: this.byId[i].node.name });
    const entries = [...(at.node.children ?? [])].sort((a, b) => b.size - a.size).map((c) => this.entry(c));
    return { id, path: at.path, size: at.node.size, crumbs, entries, map: this.map(at.node, 3) };
  }
  async search(text: string) {
    return this.byId.slice(1).filter((e) => e.node.name.toLowerCase().includes(text.toLowerCase())).map((e) => this.entry(e.node)).sort((a, b) => b.size - a.size);
  }
  async locked(paths: string[]) {
    return paths.filter((p) => ["/Users", "/Applications", "/System", "/Library", "/private", "/Users/demo", "/Users/demo/Library", "/Users/demo/Movies", "/Users/demo/Pictures", "/Users/demo/Downloads", "/Users/demo/Documents"].includes(p));
  }
  async find(path: string) {
    const at = this.byId.findIndex((e) => e.path === path);
    if (at < 0) return null;
    return this.byId[at].node.children ? at : this.byId[at].parent;
  }
  async files(filter: FileFilter): Promise<FileHit[]> {
    return this.byId.filter((e) => !e.node.children && e.node.name.includes(".") && !e.node.name.startsWith(".") && e.node.size >= filter.min_size && (!filter.category || e.node.category === filter.category))
      .map((e) => ({ path: e.path, size: e.node.size, modified: 1_790_000_000, category: e.node.category, cloned: false })).sort((a, b) => b.size - a.size);
  }
  async cleanup(): Promise<Suggestion[]> {
    const s = (rule: Suggestion["rule"], safe: boolean, gb: number, path: string): Suggestion => ({ rule, safe, size: gb * GB, items: [{ path, size: gb * GB }] });
    return [s("rust_target", true, 27, "/Users/demo/Projects/mobile-app/target"), s("node_modules", true, 19, "/Users/demo/Projects/web-shop/node_modules"), s("simulators", false, 8.1, "/Users/demo/Library/Developer/CoreSimulator/Devices/1A2B"), s("derived_data", true, 7.2, "/Users/demo/Library/Developer/Xcode/DerivedData"), s("old_installers", false, 6, "/Users/demo/Downloads/IDE-installer.dmg"), s("app_caches", false, 3.5, "/Users/demo/Library/Caches/editor")];
  }
  async duplicatesStart() { this.duplicating = 1; }
  async duplicatesCancel() { this.duplicating = 0; }
  async duplicatesStatus(): Promise<DuplicateStatus> {
    if (this.duplicating === 0) return { running: false, read: 0, groups: null };
    if (this.duplicating++ < 3) return { running: true, read: this.duplicating * 2 * GB, groups: null };
    const c = (path: string, cloned = false) => ({ path, cloned, modified: 1_790_000_000 });
    return { running: false, read: 9 * GB, groups: [{ size: 13 * GB, copies: [c("/Users/demo/Movies/event-footage/cam-b.mp4", true), c("/Users/demo/Desktop/cam-b copy.mp4", true)] }, { size: 4 * GB, copies: [c("/Users/demo/Downloads/data-2025.zip"), c("/Users/demo/Documents/data-2025.zip")] }] };
  }
  async growth(): Promise<Growth> {
    const g = (path: string, gb: number) => ({ path, change: gb * GB, size: gb * 3 * GB });
    return { since_ms: Date.now() - 7 * 86400_000, total_change: 14.8 * GB, folders: [g("/Users/demo/Projects/mobile-app/target", 8.2), g("/Users/demo/Library/Developer/CoreSimulator", 3.9), g("/Users/demo/Movies/event-footage", 1.6)] };
  }
  async historyClear() {}
  private planned: Plan | null = null;
  async plan(paths: string[]): Promise<Plan> {
    const items = paths.map((path) => ({ path, folder: true, size: this.byId.find((e) => e.path === path)?.node.size ?? 4 * GB, items: 1000 }));
    this.planned = { token: "mock", items, size: items.reduce((a, b) => a + b.size, 0), count: items.length * 1000, refused: [] };
    return this.planned;
  }
  async execute(_token: string, _mode: RemoveMode): Promise<Outcome[]> {
    return (this.planned?.items ?? []).map((i, n) => ({ path: i.path, size: i.size, error: n === 2 ? "changed" : null, refusal: n === 2 ? "changed" as const : null }));
  }
  async reveal() {}
  async quickLook() {}
  async openTrash() {}
  async openFullAccess() {}
  async activity(): Promise<DiskProcess[]> {
    const p = (title: string, name: string, pid: number, read: number, write: number, files: string[]): DiskProcess => ({ title, name, pid, processes: 1, service: null, read_bps: read * 1e6, write_bps: write * 1e6, files });
    return [{ ...p("mds_stores", "mds_stores", 310, 2.2, 5.5, ["/System/Volumes/Data/.Spotlight-V100/Store-V2/0.indexGroups"]), service: "spotlight", processes: 3 }, p("clang · mobile-app", "clang", 4102, 31, 12.4, ["/Users/demo/Library/Developer/Xcode/DerivedData/mobile-app/Build"]), p("Node · web-shop (next)", "node", 2291, 9.8, 3.1, ["/Users/demo/Projects/web-shop/.next/cache/client.pack"]), p("Editor", "Editor Helper", 981, 4.2, 1.6, ["/Users/demo/Projects/web-shop/src/index.tsx"])];
  }
  async traceStart() { this.trace = 1; }
  async traceStop() { this.trace = 0; }
  async traceRead(): Promise<TraceStatus> {
    if (!this.trace) return { running: false, left: 0, events: [], error: null, end: "stopped" };
    const n = this.trace++;
    const e = (process: string, op: "read" | "write", path: string, bytes: number, source: "disk" | "cache") => ({ time: `14:32:0${n % 10}.412000`, process, op, path, bytes, source, service: process === "mds_stores" ? "spotlight" as const : process === "backupd" ? "time_machine" as const : null });
    return { running: true, left: 600 - n, error: null, end: null, events: [e("mds_stores", "write", "/System/Volumes/Data/.Spotlight-V100/Store-V2/0.indexGroups", 2_100_000, "disk"), e("backupd", "read", "/Users/demo/Movies/final-render.mov", 8_000_000, "disk"), e("node", "read", "/Users/demo/Projects/web-shop/node_modules/react/index.js", 4096, "cache")] };
  }
}
