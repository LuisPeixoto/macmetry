<script lang="ts" generics="R">
  import type { Snippet } from "svelte";
  import { actionsFor, type Item } from "../../disk/actions.ts";
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { clampWidth, csv, lines, loadPrefs, savePrefs, shown, type Column, type Sort } from "../../table.ts";
  import ContextMenu from "../disk/ContextMenu.svelte";
  import Button from "./Button.svelte";

  let {
    id, columns, rows, rowKey, sort = null, cell, detail, isOpen, toggle, children, item, trailing, trailingWidth = 120, onopen, empty, page = 200, fill = false, hidden = [], filter = $bindable(""), picked = null, onpick,
  }: {
    /** Names the table, so its columns and order are remembered. */
    id: string;
    columns: Column<R>[];
    rows: R[];
    rowKey: (row: R) => string | number;
    sort?: Sort | null;
    cell?: Snippet<[R, Column<R>, number]>;
    /** Shown under an open row. */
    detail?: Snippet<[R]>;
    isOpen?: (row: R) => boolean;
    toggle?: (row: R) => void;
    children?: (row: R) => R[] | null;
    /** The file or folder behind a row: it gets a checkbox and a context menu. */
    item?: (row: R) => Item | null;
    trailing?: Snippet<[R]>;
    trailingWidth?: number;
    onopen?: (row: R) => void;
    empty?: string;
    page?: number;
    /** Takes the height of its parent and scrolls inside it. */
    fill?: boolean;
    /** Columns that start hidden. */
    hidden?: string[];
    /** What the person typed to filter. */
    filter?: string;
    /** The row chosen with a click, to show more about it. */
    picked?: string | number | null;
    onpick?: (row: R) => void;
  } = $props();

  // A table is one table for its whole life, so its preferences are read once.
  // svelte-ignore state_referenced_locally
  let prefs = $state(loadPrefs(id, sort, hidden));
  // svelte-ignore state_referenced_locally
  const start = sort;
  // svelte-ignore state_referenced_locally
  let limit = $state(page);
  let choosing = $state(false);
  let selected = $state.raw<Set<string | number>>(new Set());
  let menu = $state.raw<{ x: number; y: number; item: Item } | null>(null);
  let anchor = -1;

  const visible = $derived(columns.filter((c) => c.fixed || !prefs.hidden.includes(c.key)));
  const all = $derived(lines(rows, columns, prefs.sort, filter, children));
  const drawn = $derived(all.slice(0, limit));
  const chosen = $derived(item ? all.filter((l) => selected.has(rowKey(l.row))) : []);
  const growing = $derived(visible.find((c) => c.grow && !prefs.widths[c.key]));
  const width = (c: Column<R>) => prefs.widths[c.key] ?? c.width;
  const total = $derived(visible.reduce((a, c) => a + width(c), 0) + (item ? 34 : 0) + (trailing ? trailingWidth : 0));
  const span = $derived(visible.length + (item ? 1 : 0) + (trailing ? 1 : 0) + 1);

  const save = () => savePrefs(id, prefs);

  function order(c: Column<R>) {
    // Numbers start at the biggest, words at the first.
    const numeric = rows.length > 0 && typeof c.value(rows[0]) === "number";
    prefs.sort = prefs.sort?.key === c.key ? { key: c.key, desc: !prefs.sort.desc } : { key: c.key, desc: numeric };
    save();
  }

  function setWidth(key: string, w: number) {
    prefs.widths = { ...prefs.widths, [key]: clampWidth(w) };
  }

  function drag(event: PointerEvent, c: Column<R>) {
    const handle = event.currentTarget as HTMLElement;
    const from = event.clientX;
    const start = handle.parentElement!.getBoundingClientRect().width;
    handle.setPointerCapture(event.pointerId);
    const move = (e: PointerEvent) => setWidth(c.key, start + e.clientX - from);
    const end = () => { handle.removeEventListener("pointermove", move); handle.removeEventListener("lostpointercapture", end); save(); };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("lostpointercapture", end);
    event.preventDefault();
  }

  function resizeKey(event: KeyboardEvent, c: Column<R>) {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    setWidth(c.key, width(c) + (event.key === "ArrowLeft" ? -16 : 16));
    save();
  }

  function forget(key: string) {
    const { [key]: _, ...rest } = prefs.widths;
    prefs.widths = rest;
    save();
  }

  function hide(key: string, hidden: boolean) {
    prefs.hidden = hidden ? [...prefs.hidden, key] : prefs.hidden.filter((k) => k !== key);
    save();
  }

  function restore() {
    prefs = { widths: {}, hidden: [...hidden], sort: start };
    save();
  }

  /** Shift-click chooses everything between the last row clicked and this one. */
  function select(index: number, on: boolean, range: boolean) {
    const next = new Set(selected);
    const from = range && anchor >= 0 ? Math.min(anchor, index) : index;
    const to = range && anchor >= 0 ? Math.max(anchor, index) : index;
    for (let i = from; i <= to && i < drawn.length; i++) {
      if (on) next.add(rowKey(drawn[i].row));
      else next.delete(rowKey(drawn[i].row));
    }
    anchor = index;
    selected = next;
  }

  const selectAll = (on: boolean) => (selected = new Set(on ? all.map((l) => rowKey(l.row)) : []));

  function markChosen() {
    for (const line of chosen) {
      const it = item!(line.row);
      if (it?.path && !store.isMarked(it.path) && !store.locked.has(it.path)) store.toggle(it);
    }
    selected = new Set();
  }

  const copy = () => void navigator.clipboard?.writeText(csv((chosen.length ? chosen : all).map((l) => l.row), visible));

  function context(event: MouseEvent, row: R) {
    const it = item?.(row);
    if (!it?.path) return;
    event.preventDefault();
    menu = { x: event.clientX, y: event.clientY, item: it };
  }

  function rowKeys(event: KeyboardEvent, row: R) {
    if (event.target !== event.currentTarget) return;
    const at = event.currentTarget as HTMLElement;
    const it = item?.(row);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      let next = event.key === "ArrowDown" ? at.nextElementSibling : at.previousElementSibling;
      while (next && !next.matches("tr[tabindex]")) next = event.key === "ArrowDown" ? next.nextElementSibling : next.previousElementSibling;
      (next as HTMLElement | null)?.focus();
    } else if ((event.key === "ArrowRight" && toggle && !isOpen?.(row)) || (event.key === "ArrowLeft" && toggle && isOpen?.(row))) {
      event.preventDefault();
      toggle(row);
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (onpick) onpick(row);
      else (onopen ?? toggle)?.(row);
    } else if (it?.path && (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10"))) {
      event.preventDefault();
      const box = at.getBoundingClientRect();
      menu = { x: box.left + 40, y: box.bottom, item: it };
    }
  }
</script>

<div class="table-box" class:fill>
  <div class="tools">
    <input type="search" placeholder={t("table.filter")} aria-label={t("table.filter")} bind:value={filter} />
    <span class="muted count">{t("table.count", { shown: fmt.num(all.length), total: fmt.num(rows.length) })}</span>
    <span class="space"></span>
    {#if chosen.length}<Button kind="primary" onclick={markChosen}>{t("table.mark", { n: chosen.length })}</Button>{/if}
    <Button onclick={copy} disabled={!all.length}>{t(chosen.length ? "table.copy_chosen" : "table.copy")}</Button>
    <div class="columns">
      <Button onclick={() => (choosing = !choosing)}>{t("table.columns")} ▾</Button>
      {#if choosing}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="veil" onclick={() => (choosing = false)}></div>
        <div class="card popup">
          {#each columns.filter((c) => !c.fixed) as c (c.key)}
            <label><input type="checkbox" checked={!prefs.hidden.includes(c.key)} onchange={(e) => hide(c.key, !e.currentTarget.checked)} /> {c.label}</label>
          {/each}
          <Button onclick={restore}>{t("table.restore")}</Button>
        </div>
      {/if}
    </div>
  </div>

  <div class="scroller">
    <table style="min-width:{total}px">
      <colgroup>
        {#if item}<col style="width:34px" />{/if}
        {#each visible as c (c.key)}<col style={c === growing ? "" : `width:${width(c)}px`} />{/each}
        {#if trailing}<col style="width:{trailingWidth}px" />{/if}
        <col style={growing ? "width:0" : ""} />
      </colgroup>
      <thead>
        <tr>
          {#if item}<th><input type="checkbox" aria-label={t("table.select_all")} checked={!!all.length && chosen.length === all.length} onchange={(e) => selectAll(e.currentTarget.checked)} /></th>{/if}
          {#each visible as c (c.key)}
            <th class:r={c.right} aria-sort={prefs.sort?.key === c.key ? (prefs.sort.desc ? "descending" : "ascending") : "none"}>
              <button type="button" class="sort" onclick={() => order(c)}>{c.label}<span aria-hidden="true">{prefs.sort?.key === c.key ? (prefs.sort.desc ? " ↓" : " ↑") : ""}</span></button>
              <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
              <span class="grip" role="separator" aria-orientation="vertical" aria-label={t("table.resize", { name: c.label })} aria-valuenow={width(c)} tabindex="0"
                onpointerdown={(e) => drag(e, c)} ondblclick={() => forget(c.key)} onkeydown={(e) => resizeKey(e, c)}></span>
            </th>
          {/each}
          {#if trailing}<th></th>{/if}
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each drawn as { row, depth }, index (rowKey(row))}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
          <tr tabindex="0" class:selected={selected.has(rowKey(row)) || (picked !== null && rowKey(row) === picked)} class:marked={!!item?.(row)?.path && store.isMarked(item(row)!.path)}
            oncontextmenu={(e) => context(e, row)} onkeydown={(e) => rowKeys(e, row)} ondblclick={() => onopen?.(row)} onclick={() => onpick?.(row)}>
            {#if item}
              <td><input type="checkbox" aria-label={t("table.select")} checked={selected.has(rowKey(row))} onclick={(e) => select(index, e.currentTarget.checked, e.shiftKey)} /></td>
            {/if}
            {#each visible as c (c.key)}
              <td class:r={c.right} title={shown(c, row)}>
                {#if cell}{@render cell(row, c, depth)}{:else}{shown(c, row)}{/if}
              </td>
            {/each}
            {#if trailing}<td class="r">{@render trailing(row)}</td>{/if}
            <td></td>
          </tr>
          {#if detail && isOpen?.(row)}<tr class="detail"><td colspan={span}>{@render detail(row)}</td></tr>{/if}
        {/each}
      </tbody>
    </table>
    {#if !all.length}<p class="muted">{filter ? t("table.no_match") : (empty ?? "")}</p>{/if}
    {#if all.length > limit}
      <div class="more"><Button onclick={() => (limit += page)}>{t("table.more", { n: fmt.num(all.length - limit) })}</Button></div>
    {/if}
  </div>
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} title={menu.item.name} items={actionsFor(menu.item)} onclose={() => (menu = null)} />
{/if}

<style>
  .table-box { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
  .fill { height: 100%; min-height: 0; }
  .fill .scroller { flex: 1; min-height: 0; overflow: auto; }
  .tools { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .tools > input { height: 30px; width: 200px; border-radius: 9px; border: 1px solid var(--line-2); background: var(--card-2); color: var(--text); font: inherit; padding: 0 10px; }
  .count { font-size: 11.5px; }
  .space { flex: 1; }
  .columns { position: relative; }
  .veil { position: fixed; inset: 0; z-index: 9; }
  .popup { position: absolute; right: 0; top: 34px; z-index: 10; display: flex; flex-direction: column; gap: 6px; padding: 10px 12px; width: 190px; }
  label { display: flex; align-items: center; gap: 7px; cursor: pointer; }
  .scroller { overflow-x: auto; }
  table { width: 100%; table-layout: fixed; border-collapse: collapse; font-size: 12.5px; }
  th, td { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding: 6px 8px; text-align: left; }
  th { position: relative; font-weight: 600; color: var(--text-3); font-size: 11px; letter-spacing: 0.05em; text-transform: uppercase; }
  td { border-top: 1px solid var(--line); }
  .r { text-align: right; font-variant-numeric: tabular-nums; }
  .sort { border: 0; background: transparent; padding: 0; cursor: pointer; font: inherit; color: inherit; letter-spacing: inherit; text-transform: inherit; max-width: 100%; overflow: hidden; text-overflow: ellipsis; }
  .sort:hover { color: var(--text); }
  .grip { position: absolute; right: 0; top: 3px; bottom: 3px; width: 7px; cursor: col-resize; border-right: 2px solid var(--line-2); touch-action: none; }
  .grip:hover, .grip:focus-visible { border-right-color: var(--accent); }
  tbody tr:hover { background: var(--card-2); }
  tr.selected, tr.marked { background: color-mix(in srgb, var(--accent) 14%, transparent); }
  tr:focus-visible { outline-offset: -2px; }
  .detail td { white-space: normal; }
  td input, th input { accent-color: var(--accent); cursor: pointer; }
  p { margin: 12px 8px; }
  .more { display: flex; justify-content: center; padding: 10px; }
</style>
