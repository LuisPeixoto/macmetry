<script lang="ts">
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { rowsFor } from "../../processes.ts";
  import { leaders } from "../../ranks.ts";
  import { nav } from "../../stores/nav.svelte.ts";
  import { watchAllProcesses } from "../../stores/processes.ts";
  import type { AppGrowth } from "../../types.ts";
  import Button from "../ui/Button.svelte";
  import RangeLine from "../ui/RangeLine.svelte";
  import Ranks from "../ui/Ranks.svelte";
  import { live } from "../../stores/live.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { C } from "../../colors.ts";
  import Card from "../ui/Card.svelte";
  import Details from "../ui/Details.svelte";
  import StatTile from "../ui/StatTile.svelte";
  import LineChart from "../charts/LineChart.svelte";
  import StackedBar from "../charts/StackedBar.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";

  const m = $derived(live.snapshot?.memory);
  const series = $derived(live.series);
  const pct = $derived(m && m.total ? (m.used / m.total) * 100 : 0);
  const pressureTone = $derived(m?.pressure === "normal" ? "good" : m?.pressure === "warning" ? "warn" : "bad");
  // The three parts of "used" and the two that macOS gives back when needed, in the order Activity Monitor lists them.
  const segments = $derived(
    m ? [
      { label: t("mem.app"), value: m.app, color: "var(--s7)", text: fmt.bytes(m.app) },
      { label: t("mem.wired"), value: m.wired, color: "var(--s1)", text: fmt.bytes(m.wired) },
      { label: t("mem.compressed"), value: m.compressed, color: "var(--s2)", text: fmt.bytes(m.compressed) },
      { label: t("mem.cached"), value: m.cached, color: "var(--s3)", text: fmt.bytes(m.cached) },
    ] : [],
  );

  const GROWTH_HOURS = 4;
  let growing = $state.raw<AppGrowth[]>([]);

  async function load() {
    try {
      const now = Date.now();
      growing = await (await getBackend()).appGrowth(now - GROWTH_HOURS * 3600_000, now);
    } catch { /* without a history the list stays empty */ }
  }

  onMount(() => {
    const stop = watchAllProcesses();
    void load();
    const timer = setInterval(load, 60_000);
    return () => { clearInterval(timer); stop(); };
  });

  const byApp = $derived(leaders(rowsFor(live.processes, "apps"), (r) => r.memory_bytes, (v) => fmt.bytes(v)));
  /** How many bytes each byte of compressed memory holds; nothing to say while little is compressed. */
  const ratio = $derived(m && m.compressed > 64 * 1024 * 1024 ? m.compressed_original / m.compressed : null);
</script>

<ViewHeader title={t("nav.memory")} subtitle={t("mem.subtitle", { total: fmt.bytes(m?.total ?? 0) })} />

<div class="scroll">
  {#if m}
    <div class="stack">
      <Card>
        <div class="tiles">
          <StatTile label={t("mem.used")} value={fmt.bytes(m.used)} hint={t("mem.of_total", { pct: fmt.percent(pct, 0), total: fmt.bytes(m.total) })} />
          <StatTile label={t("mem.pressure")} value={t(`pressure.${m.pressure}`)} tone={pressureTone} hint={t(`mem.hint.${m.pressure}`)} />
          <StatTile label={t("mem.swap")} value={fmt.bytes(m.swap_used)} hint={m.swap_total ? t("mem.swap_of", { total: fmt.bytes(m.swap_total) }) : undefined} />
          <StatTile label={t("mem.paging")} value="{fmt.num(m.page_outs_per_s, 0)}/s" hint="{t('mem.page_ins')} {fmt.num(m.page_ins_per_s, 0)}/s" />
          {#if ratio}
            <StatTile label={t("mem.ratio")} value="{fmt.num(ratio, 1)}×" hint={t("mem.holds", { small: fmt.bytes(m.compressed), big: fmt.bytes(m.compressed_original) })} />
          {/if}
          <StatTile label={t("mem.compressions")} value="{fmt.num(m.compressions_per_s, 0)}/s" hint={t("mem.decompressions", { n: fmt.num(m.decompressions_per_s, 0) })} />
          <StatTile label={t("mem.swapping")} value={fmt.rate(m.swap_in_bps + m.swap_out_bps)} hint={t("mem.swap_direction", { read: fmt.rate(m.swap_in_bps), write: fmt.rate(m.swap_out_bps) })} />
        </div>
        <RangeLine values={series["memory.used"] ?? []} unit="bytes" />
      </Card>

      <Card title={t("mem.breakdown")} icon="memory">
        <StackedBar {segments} total={m.total} />
        <p class="muted note">{t("mem.note")}</p>
      </Card>

      <Card title={t("mem.history")} icon="memory">
        <LineChart times={live.times} height={210} unit="percent" legend={false} label={t("mem.history")}
          series={[{ key: "mem", label: t("metric.memory.used_pct"), color: C.memory, values: series["memory.used_pct"] ?? [] }]} />
      </Card>

      {#if m.swap_total > 0}
        <Card title={t("mem.swap_history")} icon="disk">
          <LineChart times={live.times} height={150} unit="bytes" legend={false} table={false} label={t("mem.swap_history")}
            series={[{ key: "swap", label: t("mem.swap"), color: C.memory, values: series["memory.swap_used"] ?? [] }]} />
        </Card>
      {/if}

      <Details id="memory">
      <div class="pair">
        <Card title={t("mem.by_app")} icon="processes"><Ranks items={byApp} color={C.memory} onopen={(i) => { const app = live.processes.find((p) => p.pid === i.pid)?.app; if (app) nav.openApp(app); }} /></Card>
        <Card title={t("mem.growing")}>
          {#if growing.length}
            <ul>
              {#each growing.slice(0, 5) as g (g.name)}
                <li><span>{g.name}</span><b class="num">+{fmt.bytes(g.growth_bytes)}</b><Button onclick={() => nav.openApp(g.name)}>{t("app.open")}</Button></li>
              {/each}
            </ul>
          {:else}
            <p class="muted none">{t("mem.none_growing", { hours: GROWTH_HOURS })}</p>
          {/if}
          <p class="muted note">{t("mem.growing_hint", { hours: GROWTH_HOURS })}</p>
        </Card>
      </div>
      </Details>
    </div>
  {/if}
</div>

<style>
  .pair { display: grid; grid-template-columns: repeat(auto-fit, minmax(360px, 1fr)); gap: 14px; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  li { display: flex; align-items: center; gap: 12px; }
  li span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .none { margin: 0; }
  .note { margin: 12px 0 0; font-size: 12px; max-width: 70ch; }
</style>
