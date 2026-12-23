// The Disk view's state. It lives outside the view so a scan and the list of things to remove survive a visit to
// another view.

import { inApp } from "../api.ts";
import { getDisk } from "../disk/api.ts";
import type { Entry, FolderView, Outcome, Plan, RemoveMode, ScanStatus } from "../disk/types.ts";

export type DiskTab = "map" | "files" | "clean" | "activity" | "volumes" | "health";
export type MapStyle = "sun" | "blocks" | "tree";

const STYLE_KEY = "macmetry.disk.map";
const COLOR_KEY = "macmetry.disk.color";
const SPLIT_KEY = "macmetry.disk.split";

function read(key: string): string | null {
  try { return localStorage.getItem(key); } catch { return null; }
}
function write(key: string, value: string) {
  try { localStorage.setItem(key, value); } catch { /* storage can be unavailable */ }
}

function saved(): MapStyle {
  try {
    const v = localStorage.getItem(STYLE_KEY);
    if (v === "blocks" || v === "tree") return v;
  } catch { /* storage can be unavailable */ }
  return "sun";
}

/** Something the person marked to remove. */
export interface Marked { path: string; size: number; name: string }

class DiskStore {
  tab = $state<DiskTab>("map");
  style = $state<MapStyle>(saved());
  /** Coloured by which folder a thing belongs to, unless the person prefers by kind. */
  colorMode = $state<"folder" | "kind">(read(COLOR_KEY) === "kind" ? "kind" : "folder");
  /** The width of the list beside the map, in pixels. */
  listWidth = $state(Number(read(SPLIT_KEY)) || 360);
  status = $state.raw<ScanStatus | null>(null);
  folder = $state.raw<FolderView | null>(null);
  marked = $state.raw<Marked[]>([]);
  /** Paths in the open folder that may not be removed. */
  locked = $state.raw<Set<string>>(new Set());
  dialog = $state<null | "review" | "permanent" | "result">(null);
  plan = $state.raw<Plan | null>(null);
  outcomes = $state.raw<Outcome[]>([]);
  mode = $state<RemoveMode>("trash");
  busy = $state(false);
  error = $state("");
  private polling = false;
  private started = false;

  setColorMode(mode: "folder" | "kind") {
    this.colorMode = mode;
    write(COLOR_KEY, mode);
  }

  setListWidth(width: number) {
    this.listWidth = Math.round(Math.min(900, Math.max(260, width)));
    write(SPLIT_KEY, String(this.listWidth));
  }

  setStyle(style: MapStyle) {
    this.style = style;
    try { localStorage.setItem(STYLE_KEY, style); } catch { /* storage can be unavailable */ }
  }

  /** Picks up a scan the backend already has, and in a plain browser starts the pretend one. */
  async init() {
    if (this.started) return;
    this.started = true;
    const disk = await getDisk();
    const status = await disk.scanStatus();
    this.status = status;
    if (status.running) void this.poll();
    else if (status.result) await this.open(0);
    else if (!inApp) await this.scan("/");
  }

  async scan(root: string) {
    this.error = "";
    try {
      await (await getDisk()).scanStart(root);
      this.folder = null;
      this.marked = [];
      void this.poll();
    } catch (e) { this.error = String(e); }
  }

  async cancel() {
    await (await getDisk()).scanCancel();
  }

  private async poll() {
    if (this.polling) return;
    this.polling = true;
    try {
      const disk = await getDisk();
      for (;;) {
        this.status = await disk.scanStatus();
        if (!this.status.running) break;
        await new Promise((r) => setTimeout(r, 300));
      }
      if (this.status.error) this.error = this.status.error;
      if (this.status.result) await this.open(0);
    } catch (e) { this.error = String(e); }
    finally { this.polling = false; }
  }

  async open(id: number, expand = false) {
    try {
      const disk = await getDisk();
      const folder = await disk.folder(id, expand);
      this.locked = new Set(await disk.locked(folder.entries.map((e) => e.path).filter(Boolean)));
      this.folder = folder;
      this.error = "";
    } catch (e) { this.error = String(e); }
  }

  /** Opens the folder that shows this path on the map. */
  async show(path: string) {
    const id = await (await getDisk()).find(path);
    if (id !== null) { this.tab = "map"; await this.open(id); }
  }

  up() {
    const crumbs = this.folder?.crumbs;
    if (crumbs && crumbs.length > 1) void this.open(crumbs[crumbs.length - 2].id);
  }

  isMarked(path: string) {
    return this.marked.some((m) => m.path === path);
  }

  toggle(item: Marked) {
    if (!item.path) return;
    this.marked = this.isMarked(item.path) ? this.marked.filter((m) => m.path !== item.path) : [...this.marked, item];
  }

  toggleEntry(e: Entry) {
    this.toggle({ path: e.path, size: e.size, name: e.name });
  }

  async review() {
    this.busy = true;
    this.error = "";
    try {
      this.plan = await (await getDisk()).plan(this.marked.map((m) => m.path));
      this.dialog = "review";
    } catch (e) { this.error = String(e); }
    finally { this.busy = false; }
  }

  async execute(mode: RemoveMode) {
    if (!this.plan || this.busy) return;
    this.busy = true;
    this.mode = mode;
    try {
      const disk = await getDisk();
      this.outcomes = await disk.execute(this.plan.token, mode);
      const gone = new Set(this.outcomes.filter((o) => !o.error).map((o) => o.path));
      this.marked = this.marked.filter((m) => !gone.has(m.path));
      this.dialog = "result";
      this.status = await disk.scanStatus();
      if (this.folder) await this.open(this.folder.id);
    } catch (e) { this.error = String(e); this.dialog = null; }
    finally { this.busy = false; this.plan = null; }
  }

  close() {
    this.dialog = null;
    this.plan = null;
  }
}

export const diskStore = new DiskStore();
