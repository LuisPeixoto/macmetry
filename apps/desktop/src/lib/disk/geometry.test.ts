import { test } from "node:test";
import assert from "node:assert/strict";
import { arcAt, arcMiddle, arcs } from "./sunburst.ts";
import { squarify, tileAt, tiles } from "./treemap.ts";
import type { MapNode } from "./types.ts";

const node = (name: string, size: number, children: MapNode[] = []): MapNode => ({ name, size, children, path: name, id: null, kind: "folder", category: "other" });
const sample = node("root", 100, [node("a", 60, [node("a1", 40), node("a2", 20)]), node("b", 30), node("c", 10)]);

test("blocks fill the area without overlapping, in proportion to size", () => {
  const rects = squarify([60, 30, 10], { x: 0, y: 0, w: 200, h: 100 });
  const areas = rects.map((r) => r.w * r.h);
  assert.ok(Math.abs(areas.reduce((a, b) => a + b, 0) - 20000) < 1e-6);
  assert.ok(Math.abs(areas[0] / areas[2] - 6) < 1e-6);
  for (const [i, a] of rects.entries()) {
    assert.ok(a.x >= -1e-9 && a.y >= -1e-9 && a.x + a.w <= 200 + 1e-6 && a.y + a.h <= 100 + 1e-6);
    for (const b of rects.slice(i + 1)) {
      const overlap = Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)) * Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y));
      assert.ok(overlap < 1e-6);
    }
  }
});

test("empty, zero and tiny inputs give no broken numbers", () => {
  assert.deepEqual(squarify([], { x: 0, y: 0, w: 10, h: 10 }), []);
  for (const rects of [squarify([0, 0], { x: 0, y: 0, w: 10, h: 10 }), squarify([5], { x: 0, y: 0, w: 0, h: 10 }), squarify([1e12, 1, 0], { x: 0, y: 0, w: 300, h: 200 })]) {
    assert.ok(rects.every((r) => [r.x, r.y, r.w, r.h].every(Number.isFinite)));
  }
});

test("children sit inside their block", () => {
  const all = tiles(sample, 600, 400);
  const a = all.find((t) => t.node.name === "a")!;
  for (const child of all.filter((t) => t.level === 1)) {
    assert.ok(child.x >= a.x && child.y >= a.y && child.x + child.w <= a.x + a.w + 1e-6 && child.y + child.h <= a.y + a.h + 1e-6);
  }
  assert.equal(all.length, 5);
});

test("a ring per level, and an arc's angle follows its size", () => {
  const all = arcs(sample);
  assert.deepEqual(all.map((a) => `${a.node.name}:${a.level}`), ["a:0", "a1:1", "a2:1", "b:0", "c:0"]);
  assert.ok(all.every((a) => [a.from, a.to, a.r0, a.r1].every(Number.isFinite)));
  assert.ok(Math.abs(all[0].to - 0.6 * Math.PI * 2) < 1e-9);
});

test("a single child and an empty folder are drawn safely", () => {
  const lone = arcs(node("r", 10, [node("x", 10)]));
  assert.equal(lone.length, 1);
  assert.ok(Math.abs(lone[0].to - lone[0].from - Math.PI * 2) < 1e-9, "a whole ring");
  assert.deepEqual(arcs(node("r", 0)), []);
  assert.deepEqual(arcs(node("r", 10, [node("tiny", 0)])), []);
});

test("the pointer finds the arc or block under it, and nothing elsewhere", () => {
  const rings = arcs(sample);
  for (const [i, arc] of rings.entries()) {
    const { x, y } = arcMiddle(arc);
    assert.equal(arcAt(rings, x, y), i);
  }
  assert.equal(arcAt(rings, 200, 200), -1, "the hole in the middle");
  assert.equal(arcAt(rings, 1, 1), -1, "outside the rings");
  const all = tiles(sample, 600, 400);
  const child = all.findIndex((t) => t.node.name === "a1");
  assert.equal(tileAt(all, all[child].x + 2, all[child].y + 2), child, "the child, not the block around it");
  assert.equal(tileAt(all, -1, 5), -1);
});
