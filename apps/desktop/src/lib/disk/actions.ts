// What can be done with a file or folder, wherever it is listed.

import { getDisk, type DiskBackend } from "./api.ts";
import { diskStore as store } from "../stores/disk.svelte.ts";
import { t } from "../stores/i18n.svelte.ts";

export interface Item { path: string; size: number; name: string; id?: number | null }
export interface Action { label: string; run: () => void }

async function call(f: (disk: DiskBackend) => Promise<void>) {
  try { await f(await getDisk()); } catch (e) { store.error = String(e); }
}

export function actionsFor(item: Item): Action[] {
  const out: Action[] = [];
  if (item.id != null) out.push({ label: t("disk.menu.open"), run: () => { store.tab = "map"; void store.open(item.id!); } });
  else out.push({ label: t("disk.menu.on_map"), run: () => void store.show(item.path) });
  out.push({ label: t("disk.menu.reveal"), run: () => void call((d) => d.reveal(item.path)) });
  out.push({ label: t("disk.menu.look"), run: () => void call((d) => d.quickLook(item.path)) });
  out.push({ label: t("disk.menu.copy"), run: () => void navigator.clipboard?.writeText(item.path) });
  if (!store.locked.has(item.path)) {
    out.push({ label: store.isMarked(item.path) ? t("disk.menu.unadd") : t("disk.menu.add"), run: () => store.toggle({ path: item.path, size: item.size, name: item.name }) });
  }
  return out;
}
