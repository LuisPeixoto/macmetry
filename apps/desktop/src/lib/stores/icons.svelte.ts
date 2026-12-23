// App icons for the process lists. Rows ask one at a time; the requests of one frame go to the app together.

import { getBackend } from "../api.ts";

/** Entries remembered before starting again: processes come and go for as long as the window is open. */
const MAX = 2000;

class Icons {
  /** By pid and name, because the system gives a pid to another program after a while. */
  private known = $state.raw(new Map<string, string | null>());
  private asking = new Set<string>();
  private queue: { key: string; pid: number }[] = [];

  get(pid: number, name: string): string | null {
    return this.known.get(`${pid} ${name}`) ?? null;
  }

  want(pid: number, name: string) {
    const key = `${pid} ${name}`;
    if (this.known.has(key) || this.asking.has(key)) return;
    this.asking.add(key);
    this.queue.push({ key, pid });
    if (this.queue.length === 1) queueMicrotask(() => void this.send());
  }

  private async send() {
    const batch = this.queue.splice(0, 256);
    if (this.queue.length) queueMicrotask(() => void this.send());
    let found: Record<number, string | null> = {};
    try {
      found = await (await getBackend()).processIcons(batch.map((b) => b.pid));
    } catch { /* without an icon the generic one stays */ }
    const next = new Map(this.known.size > MAX ? [] : this.known);
    for (const { key, pid } of batch) {
      next.set(key, found[pid] ?? null);
      this.asking.delete(key);
    }
    this.known = next;
  }
}

export const icons = new Icons();
