// Why the Mac may be slow, asked for again while a screen that shows it is open.

import { getBackend } from "../api.ts";
import { findingKey, valueKind } from "../diagnosis.ts";
import type { Diagnosis, Finding } from "../types.ts";
import { fmt } from "./fmt.svelte.ts";
import { t } from "./i18n.svelte.ts";

/** It reads a month of history and judges the last minutes, so asking more often says nothing new. */
const EVERY_MS = 15_000;

class DiagnosisStore {
  value = $state.raw<Diagnosis | null>(null);
  at = $state(0);
  error = $state("");

  async refresh() {
    try {
      this.value = await (await getBackend()).diagnose();
      this.at = Date.now();
      this.error = "";
    } catch (e) { this.error = String(e); }
  }
}

export const diagnosis = new DiagnosisStore();

/** For `onMount`. The first answer can come before the first reading, so it is asked for again soon. */
export function watchDiagnosis() {
  void diagnosis.refresh();
  const soon = setTimeout(() => void diagnosis.refresh(), 2_500);
  const timer = setInterval(() => void diagnosis.refresh(), EVERY_MS);
  return () => { clearTimeout(soon); clearInterval(timer); };
}

/** What a finding says, in the app's language. */
export function sentence(f: Finding): string {
  const kind = valueKind(f);
  const value = kind === "bytes" ? fmt.bytes(f.value) : kind === "rate" ? fmt.rate(f.value) : fmt.percent(f.value);
  return t(`finding.${findingKey(f)}`, { app: f.app ?? "", value });
}
