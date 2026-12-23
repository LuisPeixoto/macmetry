// The lowest and highest reading of each thing since the window opened.

export interface Extreme { min: number; max: number }

/** A new record with the readings folded in; what is not read this time keeps what it had. */
export function widen(seen: Record<string, Extreme>, readings: [string, number][]): Record<string, Extreme> {
  const out = { ...seen };
  for (const [key, value] of readings) {
    const e = out[key];
    out[key] = e ? { min: Math.min(e.min, value), max: Math.max(e.max, value) } : { min: value, max: value };
  }
  return out;
}
