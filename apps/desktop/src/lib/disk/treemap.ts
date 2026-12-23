// The geometry of the block map: a squarified treemap, two levels deep.

import type { MapNode } from "./types.ts";

export interface Rect { x: number; y: number; w: number; h: number }
export interface Tile extends Rect { node: MapNode; level: number }

/** Room above the children of a block for its name. */
const HEADER = 34;
const PADDING = 5;

/** Splits `area` among the sizes, keeping the pieces as square as possible. Sizes must be in descending order. */
export function squarify(sizes: number[], area: Rect): Rect[] {
  const total = sizes.reduce((a, b) => a + b, 0);
  let { x, y, w, h } = area;
  if (total <= 0 || w <= 0 || h <= 0) return sizes.map(() => ({ x, y, w: 0, h: 0 }));
  const areas = sizes.map((s) => (s * w * h) / total);
  const out: Rect[] = [];
  let start = 0;
  while (start < areas.length) {
    const side = Math.max(Math.min(w, h), 1e-9);
    let end = start, sum = 0, best = Infinity;
    while (end < areas.length) {
      const next = sum + areas[end];
      // The first of the row is its biggest and the newest its smallest.
      const worst = Math.max((side * side * areas[start]) / (next * next), (next * next) / (side * side * Math.max(areas[end], 1e-9)));
      if (worst > best) break;
      best = worst;
      sum = next;
      end++;
    }
    const thick = sum / side;
    let offset = 0;
    for (let i = start; i < end; i++) {
      const length = thick > 0 ? areas[i] / thick : 0;
      out.push(w >= h ? { x, y: y + offset, w: thick, h: length } : { x: x + offset, y, w: length, h: thick });
      offset += length;
    }
    if (w >= h) { x += thick; w -= thick; } else { y += thick; h -= thick; }
    start = end;
  }
  return out;
}

/** Blocks thinner than this in either direction cannot be seen or clicked. */
const SEEN = 3;

export function tiles(root: MapNode, width: number, height: number): Tile[] {
  const out: Tile[] = [];
  const bySize = (nodes: MapNode[]) => [...nodes].sort((a, b) => b.size - a.size);
  const top = bySize(root.children);
  squarify(top.map((n) => n.size), { x: 0, y: 0, w: width, h: height }).forEach((r, i) => {
    const node = top[i];
    if (r.w < SEEN || r.h < SEEN) return;
    out.push({ ...r, node, level: 0 });
    if (node.children.length && r.w > 90 && r.h > 70) {
      const inner = bySize(node.children);
      const area = { x: r.x + PADDING, y: r.y + HEADER, w: r.w - PADDING * 2, h: r.h - HEADER - PADDING };
      squarify(inner.map((n) => n.size), area).forEach((c, j) => { if (c.w >= SEEN && c.h >= SEEN) out.push({ ...c, node: inner[j], level: 1 }); });
    }
  });
  return out;
}

/** Which block is at a point, or -1. A child is listed after its parent, so the last match is the innermost. */
export function tileAt(all: Tile[], x: number, y: number): number {
  for (let i = all.length - 1; i >= 0; i--) {
    const t = all[i];
    if (x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h) return i;
  }
  return -1;
}
