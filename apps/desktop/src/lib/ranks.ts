// The apps (and programs outside any app) that lead by one measure.

import type { Row } from "./processes.ts";
import type { Rank } from "./components/ui/Ranks.svelte";

export function leaders(rows: Row[], of: (row: Row) => number, text: (value: number) => string, limit = 5): Rank[] {
  return rows
    .filter((r) => of(r) > 0)
    .sort((a, b) => of(b) - of(a) || a.name.localeCompare(b.name))
    .slice(0, limit)
    .map((r) => ({ key: r.key, name: r.name, pid: r.lead.pid, value: of(r), text: text(of(r)) }));
}
