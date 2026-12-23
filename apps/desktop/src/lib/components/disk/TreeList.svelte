<script lang="ts">
  import { getDisk } from "../../disk/api.ts";
  import { nodeName } from "../../disk/labels.ts";
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { Column } from "../../table.ts";
  import type { Entry, FolderView } from "../../disk/types.ts";
  import DataTable from "../ui/DataTable.svelte";

  let { folder, colorOf }: { folder: FolderView; colorOf: (e: Entry) => string } = $props();

  /** The folders opened in place, by id, with what each holds. */
  let opened = $state.raw<Record<number, Entry[]>>({});
  $effect(() => { void folder; opened = {}; });

  async function toggle(e: Entry) {
    if (e.id === null) return;
    if (opened[e.id]) {
      const { [e.id]: _, ...rest } = opened;
      opened = rest;
    } else {
      const view = await (await getDisk()).folder(e.id, false);
      opened = { ...opened, [e.id]: view.entries };
    }
  }

  /** Each entry's share of the folder that holds it. */
  const shares = $derived.by(() => {
    const out = new Map<Entry, number>();
    const walk = (entries: Entry[], total: number) => {
      for (const e of entries) {
        out.set(e, total ? (e.size / total) * 100 : 0);
        if (e.id !== null && opened[e.id]) walk(opened[e.id], e.size);
      }
    };
    walk(folder.entries, folder.size);
    return out;
  });

  const date = (s: number) => (s ? new Date(s * 1000).toLocaleDateString() : "–");
  const columns = $derived<Column<Entry>[]>([
    { key: "name", label: t("disk.col.name"), width: 180, grow: true, fixed: true, value: (e) => nodeName(e) },
    { key: "size", label: t("disk.col.size"), width: 100, right: true, value: (e) => e.size, text: (e) => fmt.disk(e.size) },
    { key: "share", label: t("disk.col.share"), width: 150, value: (e) => shares.get(e) ?? 0, text: (e) => fmt.percent(shares.get(e) ?? 0, 1) },
    { key: "items", label: t("disk.col.items"), width: 100, right: true, value: (e) => e.items, text: (e) => fmt.num(e.items) },
    { key: "changed", label: t("disk.col.changed"), width: 110, right: true, value: (e) => e.modified, text: (e) => date(e.modified) },
  ]);
</script>

<DataTable id="tree" {columns} rows={folder.entries} rowKey={(e) => e.path || `${e.kind}:${e.size}:${e.items}`} sort={{ key: "size", desc: true }} fill
  children={(e) => (e.id !== null ? (opened[e.id] ?? null) : null)} isOpen={(e) => e.id !== null && !!opened[e.id]} {toggle}
  item={(e) => (e.path ? { path: e.path, size: e.size, name: e.name, id: e.id } : null)} onopen={(e) => { if (e.id !== null) void store.open(e.id); }} empty={t("disk.empty_folder")}>
  {#snippet cell(e, c, depth)}
    {#if c.key === "name"}
      <span style="padding-left:{depth * 16}px">
        {#if e.id !== null}
          <button type="button" class="twist" tabindex="-1" aria-expanded={!!opened[e.id]} aria-label={t("disk.expand", { name: e.name })} onclick={() => toggle(e)}>{opened[e.id] ? "▾" : "▸"}</button>
        {:else}
          <span class="twist"></span>
        {/if}
        {nodeName(e)}
      </span>
    {:else if c.key === "share"}
      <div class="meter"><i style="width:{shares.get(e) ?? 0}%;background:{colorOf(e)}"></i></div>
    {:else}
      {c.text ? c.text(e) : c.value(e)}
    {/if}
  {/snippet}
</DataTable>

<style>
  .twist { display: inline-block; width: 16px; border: 0; background: transparent; padding: 0; cursor: pointer; color: var(--text-3); }
</style>
