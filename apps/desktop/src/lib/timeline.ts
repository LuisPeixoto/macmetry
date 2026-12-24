// How something that happened is shown. Kept apart from the view so it can be tested.

import type { Happening } from "./types.ts";

/** The pill's text, under `kind.`, and its colour. */
export function category(h: Happening): { key: string; tone: "plain" | "warn" | "bad" } {
  switch (h.kind) {
    case "crash":
    case "panic": return { key: "crash", tone: "bad" };
    case "spike": return { key: "spike", tone: "warn" };
    case "thermal_start": return { key: "thermal", tone: "warn" };
    case "thermal_end": return { key: "thermal", tone: "plain" };
    case "alert_fired": return { key: "alert", tone: "warn" };
    case "alert_resolved": return { key: "alert", tone: "plain" };
    case "charger_in":
    case "charger_out": return { key: "charger", tone: "plain" };
    default: return { key: h.kind, tone: "plain" };
  }
}

/** The sentence about it, under `happened.`: the form that names the app when there is one. */
export function sentenceKey(h: Happening): string {
  const names = h.app && (h.kind === "alert_fired" || h.kind === "crash" || h.kind === "spike");
  return names ? `${h.kind}_app` : h.kind;
}
