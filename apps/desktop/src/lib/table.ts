// What every table does: sort, filter, keep a tree's shape while doing both, and copy as CSV.

export interface Sort { key: string; desc: boolean }
export interface Column<R> {
  key: string;
  label: string;
  /** Width in pixels. */
  width: number;
  /** Takes the space left over until the person sets its width. */
  grow?: boolean;
  right?: boolean;
  /** Cannot be hidden. */
  fixed?: boolean;
  /** What the column sorts by. */
  value: (row: R) => string | number;
  /** What it shows and what the filter reads; the value when left out. */
  text?: (row: R) => string;
}

export interface Line<R> { row: R; depth: number }

export const MIN_WIDTH = 60;
export const MAX_WIDTH = 1600;
export const clampWidth = (w: number) => Math.round(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Number.isFinite(w) ? w : MIN_WIDTH)));

export const shown = <R>(column: Column<R>, row: R) => (column.text ? column.text(row) : String(column.value(row)));

export function sortRows<R>(rows: R[], columns: Column<R>[], sort: Sort | null): R[] {
  const column = sort && columns.find((c) => c.key === sort.key);
  if (!column) return rows;
  const flip = sort.desc ? -1 : 1;
  return [...rows].sort((a, b) => {
    const x = column.value(a), y = column.value(b);
    return flip * (typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y), undefined, { numeric: true, sensitivity: "base" }));
  });
}

/** The rows to draw: siblings sorted among themselves, and with a filter only what matches and what leads to a match. */
export function lines<R>(rows: R[], columns: Column<R>[], sort: Sort | null, filter: string, children: (row: R) => R[] | null = () => null): Line<R>[] {
  const needle = filter.trim().toLowerCase();
  const matches = (row: R) => !needle || columns.some((c) => shown(c, row).toLowerCase().includes(needle));
  const walk = (list: R[], depth: number): Line<R>[] =>
    sortRows(list, columns, sort).flatMap((row) => {
      const below = walk(children(row) ?? [], depth + 1);
      return matches(row) || below.length ? [{ row, depth }, ...below] : [];
    });
  return walk(rows, 0);
}

/** Comma-separated text. A cell that could be read as a formula by a spreadsheet is kept as text. */
export function csv<R>(rows: R[], columns: Column<R>[]): string {
  const cell = (s: string) => {
    const safe = /^[=+\-@\t\r]/.test(s) ? `'${s}` : s;
    return /[",\n\r]/.test(safe) ? `"${safe.replaceAll('"', '""')}"` : safe;
  };
  return [columns.map((c) => cell(c.label)), ...rows.map((r) => columns.map((c) => cell(shown(c, r))))].map((l) => l.join(",")).join("\n") + "\n";
}

export interface Prefs { widths: Record<string, number>; hidden: string[]; sort: Sort | null }

export function loadPrefs(id: string, sort: Sort | null, hidden: string[] = []): Prefs {
  const prefs: Prefs = { widths: {}, hidden: [...hidden], sort };
  try {
    const saved = JSON.parse(localStorage.getItem(`macmetry.table.${id}`) ?? "null") as Partial<Prefs> | null;
    for (const [k, w] of Object.entries(saved?.widths ?? {})) if (typeof w === "number") prefs.widths[k] = clampWidth(w);
    if (Array.isArray(saved?.hidden)) prefs.hidden = saved.hidden.filter((k) => typeof k === "string");
    if (typeof saved?.sort?.key === "string") prefs.sort = { key: saved.sort.key, desc: !!saved.sort.desc };
  } catch { /* a damaged or missing preference gives the defaults */ }
  return prefs;
}

export function savePrefs(id: string, prefs: Prefs) {
  try { localStorage.setItem(`macmetry.table.${id}`, JSON.stringify(prefs)); } catch { /* storage can be unavailable */ }
}
