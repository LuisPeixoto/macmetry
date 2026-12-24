<script lang="ts">
  // What happened to the Mac: a measure over time with the happenings marked on it, who was busy at a chosen moment,
  // and the list of them.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { C } from "../../colors.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { nav } from "../../stores/nav.svelte.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import { category, sentenceKey } from "../../timeline.ts";
  import type { AppAt, Happening, Unit } from "../../types.ts";
  import LineChart from "../charts/LineChart.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";
  import Card from "../ui/Card.svelte";
  import Compare from "../ui/Compare.svelte";
  import Segmented from "../ui/Segmented.svelte";

  const HOUR = 3600_000;
  const RANGES = { day: 24 * HOUR, week: 7 * 24 * HOUR, month: 30 * 24 * HOUR };
  const METRICS: Record<string, { unit: Unit; color: string; by: "cpu" | "memory" }> = {
    "cpu.total": { unit: "percent", color: C.cpu, by: "cpu" },
    "memory.used_pct": { unit: "percent", color: C.memory, by: "memory" },
    "temp.max": { unit: "celsius", color: C.temperature, by: "cpu" },
  };
  const POINTS = 480;
  /** The most rows the table shows. */
  const ROWS = 200;

  let metric = $state("cpu.total");
  let range = $state<keyof typeof RANGES>("day");
  let chart = $state.raw<{ times: number[]; values: number[]; resolution: number } | null>(null);
  let happenings = $state.raw<Happening[]>([]);
  let loaded = $state(false);
  let error = $state("");
  let picked = $state.raw<{ ts: number; apps: AppAt[] } | null>(null);
  /** Only the newest request is shown, so a slow one does not replace it. */
  let asked = 0;

  async function load(chosen: string, span: number) {
    const mine = ++asked;
    try {
      const backend = await getBackend();
      const to = Date.now();
      const [[series], found] = await Promise.all([backend.queryHistory([chosen], to - span, to, POINTS), backend.timeline(to - span, to)]);
      if (mine !== asked) return;
      chart = { times: series.points.map((p) => p.ts_ms), values: series.points.map((p) => p.avg), resolution: series.resolution_ms };
      happenings = found;
      error = "";
    } catch (e) { error = String(e); }
    loaded = true;
  }

  $effect(() => { picked = null; void load(metric, RANGES[range]); });
  onMount(() => {
    const timer = setInterval(() => void load(metric, RANGES[range]), 60_000);
    return () => clearInterval(timer);
  });

  async function pick(ts: number) {
    try { picked = { ts, apps: await (await getBackend()).appsAt(ts, METRICS[metric].by) }; }
    catch (e) { error = String(e); }
  }

  const ruleName = (id: string | null) => settings.value.alerts.find((r) => r.id === id)?.name ?? id ?? "";
  const sentence = (h: Happening) =>
    t(`happened.${sentenceKey(h)}`, {
      app: h.app ?? "",
      name: ruleName(h.subject),
      time: fmt.minutes(Math.max(1, Math.round((h.value ?? 0) / 60))),
      value: fmt.percent(h.value ?? 0),
    });
  const colour = (tone: string) => (tone === "bad" ? "var(--bad)" : tone === "warn" ? "var(--warn)" : "var(--text-3)");
  const markers = $derived(happenings.map((h) => ({ ts: h.ts_ms, color: colour(category(h).tone), label: sentence(h) })));
  const rows = $derived(happenings.slice(-ROWS).reverse());
  const share = (a: AppAt) => (METRICS[metric].by === "memory" ? fmt.bytes(a.memory_bytes) : fmt.percent(a.cpu_pct));
</script>

<ViewHeader title={t("timeline.title")} subtitle={t("timeline.subtitle")}>
  {#snippet actions()}
    <Segmented label={t("timeline.metric")} value={metric} onchange={(v) => (metric = v)} options={Object.keys(METRICS).map((key) => ({ value: key, label: t(`metric.${key}`) }))} />
    <Segmented label={t("timeline.period")} value={range} onchange={(v) => (range = v)} options={[{ value: "day", label: t("timeline.day") }, { value: "week", label: t("timeline.week") }, { value: "month", label: t("timeline.month") }]} />
  {/snippet}
</ViewHeader>

<div class="scroll">
  <div class="stack">
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if chart && chart.times.length}
      <Card title={t(`metric.${metric}`)}>
        <LineChart times={chart.times} unit={METRICS[metric].unit} height={230} resolutionMs={chart.resolution} label={t(`metric.${metric}`)} table={false}
          {markers} onpick={pick} series={[{ key: metric, label: t(`metric.${metric}`), color: METRICS[metric].color, values: chart.values }]} />
        {#if picked}
          <p class="who" role="status">
            <b>{t("timeline.at", { time: fmt.dateTime(picked.ts) })}</b>
            {#each picked.apps as a (a.name)}
              <button type="button" class="link" onclick={() => nav.openApp(a.name)}>{a.name} {share(a)}</button>
            {:else}
              <span class="muted">{t("timeline.no_apps")}</span>
            {/each}
          </p>
        {/if}
      </Card>
    {/if}

    <Compare />

    <Card title={t("timeline.events")}>
      {#if rows.length}
        <table>
          <thead><tr><th>{t("timeline.when")}</th><th>{t("timeline.type")}</th><th>{t("timeline.what")}</th></tr></thead>
          <tbody>
            {#each rows as h, k (k)}
              <tr>
                <td class="num">{fmt.dateTime(h.ts_ms)}</td>
                <td><span class="pill {category(h).tone}">{t(`kind.${category(h).key}`)}</span></td>
                <td>{sentence(h)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else if loaded}
        <p class="muted">{t("timeline.none")}</p>
      {/if}
    </Card>
  </div>
</div>

<style>
  table { width: 100%; border-collapse: collapse; font-size: 12.5px; }
  th { text-align: left; font-size: 10.5px; font-weight: 650; letter-spacing: 0.05em; text-transform: uppercase; color: var(--text-3); padding: 0 10px 8px 0; }
  td { padding: 7px 10px 7px 0; border-top: 1px solid var(--line); vertical-align: top; }
  td:first-child, td:nth-child(2) { white-space: nowrap; width: 1%; padding-right: 18px; }
  .who { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 14px; margin: 10px 0 0; font-size: 12.5px; }
  .link { border: 0; background: transparent; color: var(--accent); cursor: pointer; font-weight: 550; padding: 0; }
  .link:hover { text-decoration: underline; }
  .error { color: var(--bad); }
</style>
