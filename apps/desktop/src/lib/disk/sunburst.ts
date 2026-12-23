// The geometry of the ring map: each ring is one level deeper, and an arc's angle is its share of the opened folder.

import type { MapNode } from "./types.ts";

/** Angles run clockwise from the top, in radians. */
export interface Arc { node: MapNode; level: number; from: number; to: number; r0: number; r1: number }

export interface Rings { size: number; inner: number; ring: number; levels: number }

export const RINGS: Rings = { size: 400, inner: 72, ring: 42, levels: 3 };

/** Arcs thinner than this (in radians) are not drawn. */
const THINNEST = 0.012;

export function arcs(root: MapNode, rings: Rings = RINGS): Arc[] {
  const out: Arc[] = [];
  const walk = (node: MapNode, from: number, to: number, level: number) => {
    if (node.size <= 0 || level >= rings.levels) return;
    let at = from;
    for (const child of node.children) {
      const end = at + ((to - from) * child.size) / node.size;
      if (end - at >= THINNEST) {
        const r0 = rings.inner + level * rings.ring;
        out.push({ node: child, level, from: at, to: end, r0, r1: r0 + rings.ring - 2 });
        walk(child, at, end, level + 1);
      }
      at = end;
    }
  };
  walk(root, 0, Math.PI * 2, 0);
  return out;
}

/** Which arc is at a point of the drawing (in ring units), or -1. */
export function arcAt(pieces: Arc[], x: number, y: number, rings: Rings = RINGS): number {
  const dx = x - rings.size / 2;
  const dy = y - rings.size / 2;
  const radius = Math.hypot(dx, dy);
  const angle = (Math.atan2(dx, -dy) + Math.PI * 2) % (Math.PI * 2);
  return pieces.findIndex((p) => radius >= p.r0 && radius <= p.r1 && angle >= p.from && angle < p.to);
}

/** The middle of an arc, where its tooltip goes when it is reached by keyboard. */
export function arcMiddle(arc: Arc, rings: Rings = RINGS): { x: number; y: number } {
  const angle = (arc.from + arc.to) / 2;
  const radius = (arc.r0 + arc.r1) / 2;
  return { x: rings.size / 2 + radius * Math.sin(angle), y: rings.size / 2 - radius * Math.cos(angle) };
}
