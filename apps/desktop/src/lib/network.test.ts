import { test } from "node:test";
import assert from "node:assert/strict";
import { grouped, linkSpeed, longer, rows, totals } from "./network.ts";

const usage = {
  since_day: 20000, month_day: 20000,
  apps: [
    { name: "Mail", is_app: true, today_rx: 1, today_tx: 2, month_rx: 10, month_tx: 20 },
    { name: "Gone", is_app: true, today_rx: 0, today_tx: 0, month_rx: 500, month_tx: 0 },
  ],
};

test("an app that is busy now and was recorded has one row", () => {
  const found = rows([{ name: "Mail", is_app: true, rx_bps: 5, tx_bps: 1, connections: 2 }, { name: "Mail", is_app: false, rx_bps: 0, tx_bps: 0, connections: 1 }], usage);
  assert.deepEqual(found.map((r) => [r.key, r.rx_bps, r.today, r.month, r.connections]), [
    ["app:Mail", 5, 3, 30, 2],
    ["app:Gone", null, 0, 500, 0],
    ["program:Mail", 0, null, null, 1],
  ]);
});

test("nothing recorded is unknown, not zero", () => {
  assert.equal(totals(null), null);
  assert.equal(totals({ since_day: null, month_day: 1, apps: [] }), null);
  assert.deepEqual(totals(usage), { today: 3, month: 530 });
  assert.equal(rows([], null).length, 0);
});

test("a link speed reads the way it is sold", () => {
  assert.equal(linkSpeed(1_000_000_000, "en"), "1 Gb/s");
  assert.equal(linkSpeed(866_000_000, "en"), "866 Mb/s");
  assert.equal(linkSpeed(2_500_000_000, "pt-BR"), "2,5 Gb/s");
  assert.equal(linkSpeed(null, "en"), "–");
});

test("ten connections to one place are one line", () => {
  const web = { protocol: "TCP", address: "192.0.2.1", port: 443 };
  assert.deepEqual(grouped([web, { ...web, protocol: "UDP" }, web]).map((c) => [c.protocol, c.count]), [["TCP", 2], ["UDP", 1]]);
});

test("a history that just started does not replace the live chart", () => {
  assert.equal(longer([0, 10_000], [0, 30_000]), false);
  assert.equal(longer([0, 3600_000], [0, 30_000]), true);
  assert.equal(longer([5], []), false);
});
