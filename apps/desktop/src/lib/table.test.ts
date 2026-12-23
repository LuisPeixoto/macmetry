import { test } from "node:test";
import assert from "node:assert/strict";
import { clampWidth, csv, lines, sortRows, type Column } from "./table.ts";

interface Row { name: string; size: number; kids?: Row[] }
const columns: Column<Row>[] = [
  { key: "name", label: "Name", width: 200, value: (r) => r.name },
  { key: "size", label: "Size", width: 80, value: (r) => r.size },
];
const rows: Row[] = [{ name: "file10", size: 1 }, { name: "file2", size: 30 }, { name: "Folder", size: 20, kids: [{ name: "b", size: 2 }, { name: "a.mov", size: 9 }] }];

test("sorts numbers as numbers and names as a person reads them", () => {
  assert.deepEqual(sortRows(rows, columns, { key: "size", desc: true }).map((r) => r.size), [30, 20, 1]);
  assert.deepEqual(sortRows(rows, columns, { key: "name", desc: false }).map((r) => r.name), ["file2", "file10", "Folder"]);
  assert.equal(sortRows(rows, columns, null), rows);
  assert.equal(sortRows(rows, columns, { key: "gone", desc: false }), rows);
});

test("a tree keeps its shape when sorted, and a filter keeps the way to a match", () => {
  const all = lines(rows, columns, { key: "size", desc: true }, "", (r) => r.kids ?? null);
  assert.deepEqual(all.map((l) => `${l.depth}:${l.row.name}`), ["0:file2", "0:Folder", "1:a.mov", "1:b", "0:file10"]);
  const found = lines(rows, columns, null, "MOV", (r) => r.kids ?? null);
  assert.deepEqual(found.map((l) => l.row.name), ["Folder", "a.mov"]);
});

test("CSV quotes what needs it and never becomes a formula", () => {
  const text = csv([{ name: '=cmd("x")', size: 1 }, { name: "a,b\nc", size: 2 }], columns);
  assert.equal(text, 'Name,Size\n"\'=cmd(""x"")",1\n"a,b\nc",2\n');
});

test("widths stay usable", () => {
  assert.deepEqual([clampWidth(2), clampWidth(9999), clampWidth(NaN), clampWidth(120.4)], [60, 1600, 60, 120]);
});
