<script lang="ts">
  import { live } from "../../stores/live.svelte.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { move } from "../../order.ts";
  import type { Settings } from "../../types.ts";
  import Chip from "../ui/Chip.svelte";
  import Toggle from "../ui/Toggle.svelte";

  let { onchange }: { onchange: (patch: Partial<Settings>) => void } = $props();

  const MAX = 6;
  const CHART_ITEMS = ["cpu", "memory", "gpu", "network"];
  const s = $derived(settings.value);
  const off = $derived(!s.menu_bar_enabled);
  // The battery is offered only where there is one.
  const offered = $derived(
    ["cpu", "memory", "temp", "power", "network", "gpu", "battery"].filter((i) => i !== "battery" || live.info?.capabilities.battery),
  );
  const chosen = $derived(s.menu_bar_items.filter((i) => offered.includes(i)));
  const rest = $derived(offered.filter((i) => !s.menu_bar_items.includes(i)));

  const reorder = (from: number, to: number) => {
    // Positions are of what is on screen; an item this Mac does not have keeps its place at the end.
    const hidden = s.menu_bar_items.filter((i) => !offered.includes(i));
    const next = move(chosen, from, to);
    if (next !== chosen) onchange({ menu_bar_items: [...next, ...hidden] });
  };
  const add = (item: string) => onchange({ menu_bar_items: [...s.menu_bar_items, item] });
  const remove = (item: string) => onchange({ menu_bar_items: s.menu_bar_items.filter((i) => i !== item) });
  const toggleChart = (item: string) =>
    onchange({ menu_bar_charts: s.menu_bar_charts.includes(item) ? s.menu_bar_charts.filter((i) => i !== item) : [...s.menu_bar_charts, item] });

  // Dragging is by pointer events, which work the same in the app's web view and in a browser.
  let dragging = $state<number | null>(null);
  let over = $state<number | null>(null);
  function grab(event: PointerEvent, index: number) {
    if (off) return;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    dragging = over = index;
  }
  function drag(event: PointerEvent) {
    if (dragging === null) return;
    const row = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>("[data-row]");
    if (row) over = Number(row.dataset.row);
  }
  function drop() {
    if (dragging !== null && over !== null) reorder(dragging, over);
    dragging = over = null;
  }
</script>

<div class="items">
  <ol>
    {#each chosen as item, index (item)}
      {@const name = t(`settings.item.${item}`)}
      <li data-row={index} class:dragging={dragging === index} class:over={over === index && dragging !== index}>
        <span class="grip" aria-hidden="true" onpointerdown={(e) => grab(e, index)} onpointermove={drag} onpointerup={drop} onpointercancel={() => (dragging = over = null)}>⠿</span>
        <span class="name">{name}</span>
        {#if CHART_ITEMS.includes(item)}
          <Chip label={t("glance.chart")} on={s.menu_bar_charts.includes(item)} disabled={off} onclick={() => toggleChart(item)} />
        {/if}
        <button type="button" disabled={off || index === 0} aria-label={t("glance.earlier", { name })} onclick={() => reorder(index, index - 1)}>↑</button>
        <button type="button" disabled={off || index === chosen.length - 1} aria-label={t("glance.later", { name })} onclick={() => reorder(index, index + 1)}>↓</button>
        <button type="button" disabled={off} aria-label={t("glance.remove", { name })} onclick={() => remove(item)}>×</button>
      </li>
    {/each}
  </ol>
  {#if rest.length}
    <div class="add">
      <span class="muted">{t("glance.add")}</span>
      {#each rest as item (item)}
        <Chip label={t(`settings.item.${item}`)} on={false} disabled={off || s.menu_bar_items.length >= MAX} onclick={() => add(item)} />
      {/each}
    </div>
  {/if}
  <div class="split">
    <div>
      <div class="label">{t("glance.split")}</div>
      <div class="muted small">{t("glance.split_text")}</div>
    </div>
    <Toggle label={t("glance.split")} checked={s.menu_bar_split} disabled={off} onchange={(v) => onchange({ menu_bar_split: v })} />
  </div>
</div>

<style>
  .items { padding: 12px 0; border-top: 1px solid var(--line); }
  ol { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  li { display: flex; align-items: center; gap: 8px; padding: 4px 6px; border-radius: 9px; border: 1px solid var(--line); }
  li.dragging { opacity: 0.5; }
  li.over { border-color: var(--accent); }
  .grip { cursor: grab; color: var(--text-3); touch-action: none; user-select: none; -webkit-user-select: none; padding: 0 4px; }
  .name { flex: 1; font-weight: 540; }
  button { width: 28px; height: 28px; border-radius: 8px; border: 1px solid var(--line-2); background: transparent; color: var(--text-2); font: inherit; cursor: pointer; }
  button:hover:not(:disabled) { color: var(--text); border-color: var(--text-3); }
  button:disabled { opacity: 0.35; cursor: not-allowed; }
  .add { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 10px; }
  .split { display: flex; align-items: center; justify-content: space-between; gap: 24px; margin-top: 12px; }
  .label { font-weight: 560; }
  .small { font-size: 12px; margin-top: 2px; }
</style>
