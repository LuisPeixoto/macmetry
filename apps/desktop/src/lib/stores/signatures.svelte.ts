// Who signed the programs in the process lists. Rows ask one at a time; the requests of one frame go together.

import { getBackend } from "../api.ts";
import type { Signer } from "../types.ts";

/** Entries remembered before starting again: processes come and go for as long as the window is open. */
const MAX = 2000;
/** What the app answers in one request. */
const BATCH = 64;

class Signatures {
  /** By pid and name, because the system gives a pid to another program after a while. */
  private known = $state.raw(new Map<string, Signer | null>());
  private asking = new Set<string>();
  private queue: { key: string; pid: number }[] = [];

  /** `undefined` until it has been asked. */
  get(pid: number, name: string): Signer | null | undefined {
    return this.known.get(`${pid} ${name}`);
  }

  want(pid: number, name: string) {
    const key = `${pid} ${name}`;
    if (this.known.has(key) || this.asking.has(key)) return;
    this.asking.add(key);
    this.queue.push({ key, pid });
    if (this.queue.length === 1) queueMicrotask(() => void this.send());
  }

  private async send() {
    // One batch at a time: checking large programs takes a while.
    while (this.queue.length) {
      const batch = this.queue.slice(0, BATCH);
      let found: Record<number, Signer | null> = {};
      try {
        found = await (await getBackend()).processSignatures(batch.map((b) => b.pid));
      } catch { /* shown as unknown */ }
      const next = new Map(this.known.size > MAX ? [] : this.known);
      for (const { key, pid } of batch) {
        next.set(key, found[pid] ?? null);
        this.asking.delete(key);
      }
      this.known = next;
      this.queue.splice(0, batch.length);
    }
  }
}

export const signatures = new Signatures();
