import assert from "node:assert/strict";
import { test } from "node:test";
import en from "./i18n/en.ts";
import { category, sentenceKey } from "./timeline.ts";
import type { Happening, HappeningKind } from "./types.ts";

const KINDS: HappeningKind[] = ["restart", "sleep", "thermal_start", "thermal_end", "charger_in", "charger_out", "alert_fired", "alert_resolved", "crash", "panic", "spike"];

test("every kind of happening has a pill and a sentence, with or without an app", () => {
  for (const kind of KINDS) {
    for (const app of [null, "Docker"]) {
      const h: Happening = { ts_ms: 0, kind, app, subject: null, value: null };
      assert.ok(en[`kind.${category(h).key}`], `pill of ${kind}`);
      assert.ok(en[`happened.${sentenceKey(h)}`], `sentence of ${kind}`);
    }
  }
});
