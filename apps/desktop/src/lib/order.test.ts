import { test } from "node:test";
import assert from "node:assert/strict";
import { move } from "./order.ts";

test("moves an entry without changing the given list", () => {
  const list = ["cpu", "memory", "temp"];
  assert.deepEqual(move(list, 0, 2), ["memory", "temp", "cpu"]);
  assert.deepEqual(move(list, 2, 1), ["cpu", "temp", "memory"]);
  assert.deepEqual(list, ["cpu", "memory", "temp"]);
});

test("a move past either end changes nothing", () => {
  const list = ["cpu", "memory"];
  for (const [from, to] of [[0, -1], [1, 2], [2, 0], [-1, 0], [1, 1]]) assert.equal(move(list, from, to), list);
});
