<script lang="ts">
  import { entryNote, nodeName } from "../../disk/labels.ts";
  import { diskStore } from "../../stores/disk.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { lines, type Column } from "../../table.ts";
  import type { Entry, FolderView } from "../../disk/types.ts";
  import Select from "../ui/Select.svelte";

  let { folder, hovered, colorOf, onhover, onopen, onmenu }: {
    folder: FolderView; hovered: string; colorOf: (e: Entry) => string; onhover: (path: string) => void; onopen: (id: number) => void; onmenu: (e: Entry, x: number, y: number) => void;
  } = $props();

  let key = $state<"size" | "name" | "items" | "changed">("size");
  let desc = $state(true);
  let filter = $state("");
  const columns: Column<Entry>[] = [
    { key: "name", label: "", width: 0, value: (e) => nodeName(e) },
    { key: "size", label: "", width: 0, value: (e) => e.size },
    { key: "items", label: "", width: 0, value: (e) => e.items },
    { key: "changed", label: "", width: 0, value: (e) => e.modified },
  ];
  const shown = $derived(lines(folder.entries, columns, { key, desc }, filter).map((l) => l.row));

  function menuAt(e: Entry, event: MouseEvent) {
    event.preventDefault();
    onmenu(e, event.clientX, event.clientY);
  }
</script>

<section class="card">
  <header><span class="eyebrow ell">{folder.crumbs.at(-1)?.name}</span><span class="eyebrow">{fmt.disk(folder.size)}</span></header>
  <div class="tools">
    <input type="search" placeholder={t("table.filter")} aria-label={t("table.filter")} bind:value={filter} />
    <Select label={t("table.sort_by")} value={key} onchange={(v) => { key = v; desc = v !== "name"; }}
      options={[{ value: "size", label: t("disk.col.size") }, { value: "name", label: t("disk.col.name") }, { value: "items", label: t("disk.col.items") }, { value: "changed", label: t("disk.col.changed") }]} />
    <button type="button" class="way" aria-label={t("table.reverse")} title={t("table.reverse")} onclick={() => (desc = !desc)}>{desc ? "↓" : "↑"}</button>
  </div>
  {#if !folder.entries.length}<p class="muted">{t("disk.empty_folder")}</p>{/if}
  <ul onmouseleave={() => onhover("")}>
    {#each shown.slice(0, 500) as e, i (e.path || `${e.kind}:${i}`)}
      {@const locked = !e.path || diskStore.locked.has(e.path)}
      {@const marked = diskStore.isMarked(e.path)}
      <li class:on={!!hovered && e.path === hovered} class:marked onmouseenter={() => onhover(e.path)} oncontextmenu={(event) => menuAt(e, event)}>
        <i style="background:{colorOf(e)}"></i>
        <button type="button" class="what" disabled={e.id === null && !e.path} onclick={() => { if (e.id !== null) onopen(e.id); }}
          onkeydown={(event) => { if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) { event.preventDefault(); const r = event.currentTarget.getBoundingClientRect(); onmenu(e, r.left, r.bottom); } }}>
          <span class="ell name">{nodeName(e)}</span>
          <span class="ell muted note">{entryNote(e)}</span>
        </button>
        <span class="num size">{fmt.disk(e.size)}<span class="muted note">{fmt.percent(folder.size ? (e.size / folder.size) * 100 : 0, 1)}</span></span>
        <button type="button" class="add" disabled={locked} aria-pressed={marked}
          aria-label={locked ? t("disk.protected", { name: nodeName(e) }) : marked ? t("disk.remove_mark", { name: e.name }) : t("disk.add", { name: e.name })}
          onclick={() => diskStore.toggleEntry(e)}>{locked ? "–" : marked ? "✓" : "+"}</button>
      </li>
    {/each}
  </ul>
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; padding: 12px 12px 6px; }
  header { display: flex; justify-content: space-between; gap: 10px; margin-bottom: 6px; }
  .ell { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tools { display: flex; gap: 6px; margin-bottom: 4px; }
  .tools input { flex: 1; min-width: 0; height: 30px; border-radius: 9px; border: 1px solid var(--line-2); background: var(--card-2); color: var(--text); font: inherit; padding: 0 10px; }
  .way { width: 30px; height: 30px; border-radius: 9px; border: 1px solid var(--line-2); background: var(--card-2); cursor: pointer; }
  ul { list-style: none; margin: 0; padding: 0; overflow-y: auto; min-height: 0; }
  li { display: grid; grid-template-columns: 9px minmax(0, 1fr) auto 26px; align-items: center; gap: 9px; padding: 6px 4px; border-top: 1px solid var(--line); }
  li.on { background: var(--card-2); }
  li.marked { background: color-mix(in srgb, var(--accent) 14%, transparent); }
  i { width: 9px; height: 9px; border-radius: 3px; }
  .what { border: 0; background: transparent; padding: 0; text-align: left; cursor: pointer; min-width: 0; }
  .what:disabled { cursor: default; }
  .name { font-weight: 550; }
  .note { display: block; font-size: 11px; }
  .size { text-align: right; }
  .add { width: 26px; height: 24px; border-radius: 7px; border: 1px solid var(--line-2); background: var(--card-2); cursor: pointer; }
  .add:disabled { opacity: 0.4; cursor: default; }
</style>
