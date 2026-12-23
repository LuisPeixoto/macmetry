// The geometry of the ring map: each ring is one level deeper, and an arc's angle is its share of the opened folder.

import type { MapNode } from "./types.ts";

export interface Arc { node: MapNode; level: number; d: string }

export interface Rings { size: number; inner: number; ring: number; levels: number }

export const RINGS: Rings = { size: 400, inner: 72, ring: 42, levels: 3 };

/** Arcs thinner than this (in radians) are not drawn. */
const THINNEST = 0.012;

export function arcs(root: MapNode, rings: Rings = RINGS): Arc[] {
  const out: Arc[] = [];
  const centre = rings.size / 2;
  const point = (r: number, a: number) => `${(centre + r * Math.sin(a)).toFixed(2)} ${(centre - r * Math.cos(a)).toFixed(2)}`;
  const walk = (node: MapNode, from: number, to: number, level: number) => {
    if (node.size <= 0 || level >= rings.levels) return;
    let at = from;
    for (const child of node.children) {
      // A lone child fills the circle, and a full circle cannot be drawn as one arc.
      const end = Math.min(at + ((to - from) * child.size) / node.size, from + Math.PI * 2 - 0.0005);
      if (end - at >= THINNEST) {
        const r0 = rings.inner + level * rings.ring;
        const r1 = r0 + rings.ring - 2;
        const big = end - at > Math.PI ? 1 : 0;
        out.push({ node: child, level, d: `M${point(r1, at)}A${r1} ${r1} 0 ${big} 1 ${point(r1, end)}L${point(r0, end)}A${r0} ${r0} 0 ${big} 0 ${point(r0, at)}Z` });
        walk(child, at, end, level + 1);
      }
      at = end;
    }
  };
  walk(root, 0, Math.PI * 2, 0);
  return out;
}
