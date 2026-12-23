<script lang="ts">
  import { CATEGORY_COLOR } from "../../disk/colors.ts";
  import { entryNote, nodeName } from "../../disk/labels.ts";
  import { diskStore } from "../../stores/disk.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { Entry, FolderView } from "../../disk/types.ts";

  let { folder, hovered, onhover, onopen, onmenu }: {
    folder: FolderView; hovered: string; onhover: (path: string) => void; onopen: (id: number) => void; onmenu: (e: Entry, x: number, y: number) => void;
  } = $props();

  function menuAt(e: Entry, event: MouseEvent) {
    event.preventDefault();
    onmenu(e, event.clientX, event.clientY);
  }
</script>

<section class="card">
  <header><span class="eyebrow ell">{folder.crumbs.at(-1)?.name}</span><span class="eyebrow">{fmt.disk(folder.size)}</span></header>
  {#if !folder.entries.length}<p class="muted">{t("disk.empty_folder")}</p>{/if}
  <ul onmouseleave={() => onhover("")}>
    {#each folder.entries.slice(0, 300) as e, i (e.path || `${e.kind}:${i}`)}
      {@const locked = !e.path || diskStore.locked.has(e.path)}
      {@const marked = diskStore.isMarked(e.path)}
      <li class:on={!!hovered && e.path === hovered} class:marked onmouseenter={() => onhover(e.path)} oncontextmenu={(event) => menuAt(e, event)}>
        <i style="background:{CATEGORY_COLOR[e.category]}"></i>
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
