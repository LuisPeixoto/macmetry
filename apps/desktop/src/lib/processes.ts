// The processes as rows: a flat list, one row per app with its processes under it, or the parent and child tree.
// Pure, so the sums and the shape are tested.

import type { ProcessSample } from "./types.ts";

export type Mode = "apps" | "tree" | "list";
export const MODES: Mode[] = ["apps", "tree", "list"];

export interface Row {
  /** Unique among the rows, and the same from one reading to the next. */
  key: string;
  name: string;
  /** The process of the row, or the oldest one of a group. */
  lead: ProcessSample;
  /** Whether the row stands for an app's processes added together. */
  group: boolean;
  /** How many processes it stands for. */
  count: number;
  cpu_pct: number;
  memory_bytes: number;
  /** `null` for a group: peaks reached at different times cannot be added. */
  peak_memory_bytes: number | null;
  cpu_time_ms: number;
  /** 0 when unknown. */
  started_ms: number;
  wakeups_per_s: number;
  /** `null` where the Mac does not count energy. */
  power_w: number | null;
  translated: boolean | null;
  threads: number;
  disk_read_bps: number;
  disk_write_bps: number;
  children: Row[];
}

const leaf = (p: ProcessSample): Row => ({
  key: `p${p.pid}`, name: p.name, lead: p, group: false, count: 1, cpu_pct: p.cpu_pct, memory_bytes: p.memory_bytes,
  peak_memory_bytes: p.peak_memory_bytes, cpu_time_ms: p.cpu_time_ms, started_ms: p.started_ms,
  wakeups_per_s: p.wakeups_per_s, power_w: p.power_w, translated: p.translated, threads: p.threads, disk_read_bps: p.disk_read_bps,
  disk_write_bps: p.disk_write_bps, children: [],
});

const sum = (list: ProcessSample[], of: (p: ProcessSample) => number) => list.reduce((a, p) => a + of(p), 0);
/** The power of those that report it; `null` when none does. */
const power = (list: ProcessSample[]) => (list.every((p) => p.power_w === null) ? null : sum(list, (p) => p.power_w ?? 0));

/** One row per app, holding its processes. A process outside any app, or alone in one, is a row of its own. */
function byApp(processes: readonly ProcessSample[]): Row[] {
  const apps = new Map<string, ProcessSample[]>();
  const rows: Row[] = [];
  for (const p of processes) {
    if (!p.app) rows.push(leaf(p));
    else apps.set(p.app, [...(apps.get(p.app) ?? []), p]);
  }
  for (const [app, list] of apps) {
    if (list.length === 1) {
      rows.push({ ...leaf(list[0]), name: app });
      continue;
    }
    const age = (p: ProcessSample) => p.started_ms || Number.MAX_SAFE_INTEGER;
    const lead = list.reduce((a, p) => (age(p) < age(a) || (age(p) === age(a) && p.pid < a.pid) ? p : a));
    const translated = list.some((p) => p.translated) ? true : list.every((p) => p.translated === false) ? false : null;
    rows.push({
      key: `a${app}`, name: app, lead, group: true, count: list.length,
      cpu_pct: sum(list, (p) => p.cpu_pct), memory_bytes: sum(list, (p) => p.memory_bytes), peak_memory_bytes: null,
      cpu_time_ms: sum(list, (p) => p.cpu_time_ms), started_ms: lead.started_ms,
      wakeups_per_s: sum(list, (p) => p.wakeups_per_s), power_w: power(list), translated, threads: sum(list, (p) => p.threads),
      disk_read_bps: sum(list, (p) => p.disk_read_bps), disk_write_bps: sum(list, (p) => p.disk_write_bps),
      children: list.map(leaf),
    });
  }
  return rows;
}

/** Children under their parents. A process whose parent is not listed is a root, and every process appears once even
 * if the parent ids form a loop (ids are reused, and they are read one after the other). */
function tree(processes: readonly ProcessSample[]): Row[] {
  const rows = new Map(processes.map((p) => [p.pid, leaf(p)]));
  const below = new Map<number, Row[]>();
  for (const row of rows.values()) {
    const { pid, ppid } = row.lead;
    if (ppid !== pid && rows.has(ppid)) below.set(ppid, [...(below.get(ppid) ?? []), row]);
  }
  const seen = new Set<number>();
  const place = (row: Row): Row => {
    seen.add(row.lead.pid);
    row.children = (below.get(row.lead.pid) ?? []).filter((c) => !seen.has(c.lead.pid)).map(place);
    return row;
  };
  const roots = [...rows.values()].filter((r) => r.lead.ppid === r.lead.pid || !rows.has(r.lead.ppid)).map(place);
  for (const row of rows.values()) if (!seen.has(row.lead.pid)) roots.push(place(row));
  return roots;
}

export function rowsFor(processes: readonly ProcessSample[], mode: Mode): Row[] {
  if (mode === "apps") return byApp(processes);
  if (mode === "tree") return tree(processes);
  return processes.map(leaf);
}

/** The row with this key, at any depth. */
export function findRow(rows: Row[], key: string): Row | null {
  for (const row of rows) {
    const found = row.key === key ? row : findRow(row.children, key);
    if (found) return found;
  }
  return null;
}

/** The app bundle a program is in, or the program itself. */
export function location(path: string): string {
  const at = path.indexOf(".app/");
  return at < 0 ? path : path.slice(0, at + 4);
}

/** The app using the processor most, leaving out macmetry itself and programs that are part of no app. */
export function heaviestApp(processes: readonly ProcessSample[]): string | null {
  const use = new Map<string, number>();
  for (const p of processes) if (p.app && p.app !== "macmetry") use.set(p.app, (use.get(p.app) ?? 0) + p.cpu_pct);
  let best: string | null = null;
  for (const [name, cpu] of use) if (best === null || cpu > use.get(best)!) best = name;
  return best;
}
