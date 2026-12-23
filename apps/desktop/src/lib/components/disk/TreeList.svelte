<script lang="ts">
  import { getDisk } from "../../disk/api.ts";
  import { CATEGORY_COLOR } from "../../disk/colors.ts";
  import { nodeName } from "../../disk/labels.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { Entry, FolderView } from "../../disk/types.ts";

  let { folder, onopen, onmenu }: { folder: FolderView; onopen: (id: number) => void; onmenu: (e: Entry, x: number, y: number) => void } = $props();

  /** The folders opened in place, by id, with what each holds. */
  let opened = $state.raw<Record<number, Entry[]>>({});
  $effect(() => { void folder; opened = {}; });

  async function toggle(id: number) {
    if (opened[id]) {
      const { [id]: _, ...rest } = opened;
      opened = rest;
    } else {
      const view = await (await getDisk()).folder(id, false);
      opened = { ...opened, [id]: view.entries };
    }
  }

  const rows = $derived.by(() => {
    const out: { entry: Entry; depth: number; share: number }[] = [];
    const walk = (entries: Entry[], depth: number, total: number) => {
      for (const entry of entries.slice(0, 300)) {
        out.push({ entry, depth, share: total ? entry.size / total : 0 });
        if (entry.id !== null && opened[entry.id]) walk(opened[entry.id], depth + 1, entry.size);
      }
    };
    walk(folder.entries, 0, folder.size);
    return out;
  });

  const date = (s: number) => (s ? new Date(s * 1000).toLocaleDateString() : "–");
</script>

<div class="wrap">
  <table class="table">
    <thead><tr><th>{t("disk.col.name")}</th><th>{t("disk.col.share")}</th><th class="r">{t("disk.col.size")}</th><th class="r">{t("disk.col.items")}</th><th class="r">{t("disk.col.changed")}</th></tr></thead>
    <tbody>
      {#each rows as { entry, depth, share }, i (entry.path || `${depth}:${entry.kind}:${i}`)}
        <tr oncontextmenu={(e) => { e.preventDefault(); onmenu(entry, e.clientX, e.clientY); }}>
          <td class="name" style="padding-left:{depth * 16}px">
            {#if entry.id !== null}
              <button type="button" class="twist" aria-expanded={!!opened[entry.id]} aria-label={t("disk.expand", { name: entry.name })} onclick={() => toggle(entry.id!)}>{opened[entry.id] ? "▾" : "▸"}</button>
              <button type="button" class="link" ondblclick={() => onopen(entry.id!)} onclick={() => toggle(entry.id!)} onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); onopen(entry.id!); } }}>{entry.name}</button>
            {:else}
              <span class="twist"></span><span>{nodeName(entry)}</span>
            {/if}
          </td>
          <td><div class="meter"><i style="width:{share * 100}%;background:{CATEGORY_COLOR[entry.category]}"></i></div></td>
          <td class="r num">{fmt.disk(entry.size)}</td>
          <td class="r num muted">{fmt.num(entry.items)}</td>
          <td class="r num muted">{date(entry.modified)}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .wrap { container-type: inline-size; height: 100%; overflow: auto; }
  /* A narrow window keeps the name and the size. */
  @container (max-width: 520px) { th:nth-child(4), td:nth-child(4), th:nth-child(5), td:nth-child(5) { display: none; } }
  @container (max-width: 360px) { th:nth-child(2), td:nth-child(2) { display: none; } }
  .table td { padding-top: 5px; padding-bottom: 5px; }
  .table td.name { max-width: 0; width: 45%; }
  .twist { display: inline-block; width: 16px; border: 0; background: transparent; padding: 0; cursor: pointer; color: var(--text-3); }
  .link { border: 0; background: transparent; padding: 0; cursor: pointer; }
</style>
