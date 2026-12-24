<script lang="ts">
  // What shows without opening the window, previewed with the real readings, and where it is all chosen.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import type { Settings } from "../../types.ts";
  import { CHART_ITEMS, chartBars, compactReadings, menuBarReadings, widgetCards } from "../../widgets.ts";
  import CompactOptions from "../glance/CompactOptions.svelte";
  import MenuBarItems from "../glance/MenuBarItems.svelte";
  import WidgetCard from "../glance/WidgetCard.svelte";
  import WidgetOptions from "../glance/WidgetOptions.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";
  import Card from "../ui/Card.svelte";

  let error = $state("");
  async function set(patch: Partial<Settings>) {
    try { await settings.update(patch); error = ""; }
    catch (e) { error = String(e); }
  }

  let usual = $state<number | null>(null);
  onMount(() => {
    void getBackend().then(async (b) => (usual = (await b.usual("cpu.total", [Date.now()]))[0] ?? null)).catch(() => {});
  });

  const s = $derived(settings.value);
  const snapshot = $derived(live.snapshot);
  const bar = $derived(snapshot ? menuBarReadings(snapshot, s.menu_bar_items) : []);
  const charted = (id: string) => CHART_ITEMS.includes(id) && s.menu_bar_charts.includes(id);
  const cards = $derived(snapshot ? widgetCards(snapshot, s.widgets, usual, { t, fmt }) : []);
  const compact = $derived(snapshot ? compactReadings(snapshot, { t, fmt }) : []);
</script>

<ViewHeader title={t("nav.glance")} subtitle={t("glance.subtitle")} />

<div class="scroll">
  <div class="stack">
    {#if error}<p class="msg" role="alert">{error}</p>{/if}

    <Card title={t("glance.bar")} icon="glance">
      {#if s.menu_bar_enabled}
        <div class="preview bar" class:split={s.menu_bar_split} aria-label={t("glance.preview")}>
          {#each bar as r (r.id)}
            <span class="reading num">{r.text}{#if charted(r.id)}
              <span class="chart" aria-hidden="true">{#each chartBars(r.id, live.series) as h, i (i)}<i style="height:{h == null ? 0 : Math.max(1, h * 11)}px"></i>{/each}</span>
            {/if}</span>
          {/each}
        </div>
      {:else}
        <p class="muted">{t("glance.bar_off")}</p>
      {/if}
      <MenuBarItems onchange={set} />
    </Card>

    <Card title={t("widgets.title")} icon="overview">
      {#if cards.length}
        <div class="preview grid" aria-label={t("glance.preview")}>
          {#each cards as card (card.id)}<WidgetCard {card} />{/each}
        </div>
      {/if}
      <WidgetOptions onchange={set} />
    </Card>

    <Card title={t("compact.title")} icon="app">
      <div class="preview compact" aria-label={t("glance.preview")}>
        {#each compact as r (r.id)}
          <div><div class="name">{r.name}</div><div class="value num">{r.value}</div></div>
        {/each}
      </div>
      <CompactOptions onchange={set} />
    </Card>
  </div>
</div>

<style>
  .preview { margin-bottom: 14px; }
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; padding: 8px 14px; border-radius: 9px; background: var(--card-2); border: 1px solid var(--line); font-size: 13px; min-height: 36px; }
  .split .reading { padding: 1px 8px; border-radius: 6px; border: 1px solid var(--line-2); }
  .reading { display: inline-flex; align-items: center; gap: 5px; white-space: nowrap; }
  .chart { display: inline-flex; align-items: flex-end; gap: 1px; height: 11px; }
  .chart i { width: 2px; background: var(--text); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, 150px); gap: 12px; }
  .compact { display: flex; gap: 34px; padding: 12px 18px; width: fit-content; min-width: 300px; border-radius: 14px; background: var(--card-2); border: 1px solid var(--line); }
  .name { font-size: 11px; font-weight: 650; letter-spacing: 0.06em; color: var(--text-3); }
  .value { font-size: 24px; font-weight: 660; white-space: nowrap; }
  .msg { color: var(--bad); margin: 0; }
</style>
