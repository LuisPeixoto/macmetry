import assert from "node:assert/strict";
import { test } from "node:test";
import { adviceKey, findingKey, quitHelps, valueKind } from "./diagnosis.ts";
import en from "./i18n/en.ts";
import type { Finding, FindingCode } from "./types.ts";

const CODES: FindingCode[] = ["memory_pressure", "swapping", "cpu_busy", "throttling", "disk_almost_full", "heavy_writes", "app_memory_unusual", "app_cpu_unusual", "drive_failing"];
/** Findings the Rust side never names an app for, and ones it always does. */
const NEVER: FindingCode[] = ["disk_almost_full", "drive_failing"];
const ALWAYS: FindingCode[] = ["app_memory_unusual", "app_cpu_unusual"];
const finding = (code: FindingCode, app: string | null): Finding => ({ code, app, severity: "warning", value: 1, normal: null });

test("every finding has a sentence and an advice to show", () => {
  for (const code of CODES) {
    for (const app of [NEVER.includes(code) ? undefined : "Docker", ALWAYS.includes(code) ? undefined : null]) {
      if (app === undefined) continue;
      const f = finding(code, app);
      assert.ok(en[`finding.${findingKey(f)}`], findingKey(f));
      assert.ok(en[`advice.${adviceKey(f)}`], adviceKey(f));
    }
  }
});

test("quitting is offered only where it could help", () => {
  assert.equal(quitHelps(finding("cpu_busy", "Docker")), true);
  assert.equal(quitHelps(finding("cpu_busy", null)), false);
  assert.equal(quitHelps(finding("disk_almost_full", "Docker")), false);
  assert.equal(valueKind(finding("swapping", null)), "bytes");
  assert.equal(valueKind(finding("heavy_writes", null)), "rate");
});
