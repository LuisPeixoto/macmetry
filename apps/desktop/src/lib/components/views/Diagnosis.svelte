<script lang="ts">
  // Why the Mac may be slow: what stands out, what can be done, the evidence and today against the usual.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { C } from "../../colors.ts";
  import { adviceKey, findingId, quitHelps } from "../../diagnosis.ts";
  import { diagnosis, sentence, watchDiagnosis } from "../../stores/diagnosis.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { nav } from "../../stores/nav.svelte.ts";
  import { watchAllProcesses } from "../../stores/processes.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import type { DriveReport, Evidence, Finding, Forecast } from "../../types.ts";
  import LineChart from "../charts/LineChart.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";
  import Quit from "../processes/Quit.svelte";
  import Button from "../ui/Button.svelte";
  import Card from "../ui/Card.svelte";
  import Icon from "../ui/Icon.svelte";

  const RANGE_MS = 4 * 3600_000;
  const POINTS = 240;

  let chart = $state.raw<{ times: number[]; now: (number | null)[]; usual: (number | null)[]; resolution: number } | null>(null);
  let ignored = $state.raw<string[]>([]);

  async function loadChart() {
    try {
      const backend = await getBackend();
      const to = Date.now();
      const [series] = await backend.queryHistory(["cpu.total"], to - RANGE_MS, to, POINTS);
      const times = series.points.map((p) => p.ts_ms);
      chart = { times, now: series.points.map((p) => p.avg), usual: await backend.usual("cpu.total", times), resolution: series.resolution_ms };
    } catch { chart = null; }
  }

  let forecasts = $state.raw<Forecast[]>([]);
  let drives = $state.raw<DriveReport[]>([]);

  onMount(() => {
    void getBackend().then(async (b) => {
      forecasts = await b.forecasts();
      drives = await b.driveHealth();
    }).catch(() => {});
    const stops = [watchDiagnosis(), watchAllProcesses()];
    void loadChart();
    const timer = setInterval(() => void loadChart(), 60_000);
    return () => { clearInterval(timer); stops.forEach((stop) => stop()); };
  });

  const d = $derived(diagnosis.value);
  const findings = $derived((d?.findings ?? []).filter((f) => !ignored.includes(findingId(f))));
  const recordsApps = $derived(!!(settings.value?.record_history && settings.value.record_apps));
  const hasUsual = $derived(!!chart?.usual.some((v) => v !== null));

  /** The processes of an app, the way the list of processes groups them. */
  const pidsOf = (app: string) => live.processes.filter((p) => (p.app ?? p.name) === app).map((p) => p.pid);
  const isApp = (app: string) => live.processes.some((p) => p.app === app);

  function evidence(e: Evidence, value: number): string {
    if (e.metric === "memory.pressure") return t(`pressure.${["normal", "warning", "critical"][value] ?? "normal"}`);
    const unit = live.info?.metrics.find((m) => m.key === e.metric)?.unit ?? "percent";
    return fmt.value(unit, value);
  }
  /** A span a person can picture: days, then months, then years. */
  const span = (days: number) =>
    days < 60 ? t("forecast.days", { n: Math.max(1, Math.round(days)) }) : days < 730 ? t("forecast.months", { n: Math.round(days / 30) }) : t("forecast.years", { n: Math.round(days / 365) });
  const predictions = $derived([
    ...forecasts.map((f) => ({ key: f.kind, text: t(`forecast.${f.kind}`, { time: span(f.days) }), note: t("forecast.from", { n: f.from_days }) })),
    ...drives.flatMap((d) => (d.lifetime?.days_left != null ? [{ key: d.id, text: t("forecast.drive", { name: d.model, time: span(d.lifetime.days_left) }), note: t("forecast.drive_note") }] : [])),
  ]);
  const ignore = (f: Finding) => (ignored = [...ignored, findingId(f)]);
</script>

<ViewHeader title={t("diag.title")} subtitle={t("diag.subtitle")}>
  {#snippet actions()}
    {#if diagnosis.at}<span class="pill">{t("diag.updated", { time: fmt.clock(diagnosis.at, false) })}</span>{/if}
  {/snippet}
</ViewHeader>

<div class="scroll">
  <div class="stack">
    {#if diagnosis.error}<p class="error" role="alert">{diagnosis.error}</p>{/if}
    {#if d}
      <section class="summary" class:slow={findings.length > 0} role="status">
        <Icon name={findings.length ? "diagnosis" : "check"} size={24} />
        <div>
          <b>{findings.length ? sentence(findings[0]) : t("diag.clear_title")}</b>
          <span class="sub">{findings.length ? t("diag.banner_title") : t("diag.clear_text")}</span>
        </div>
      </section>

      {#if findings.length}
        <Card title={t("diag.todo")}>
          <ol>
            {#each findings as f, i (findingId(f))}
              <li>
                <span class="n">{i + 1}</span>
                <div class="body">
                  <b>{sentence(f)}</b>
                  <span class="sub">{t(`advice.${adviceKey(f)}`, { app: f.app ?? "" })}</span>
                  <div class="buttons">
                    {#if quitHelps(f) && f.app && pidsOf(f.app).length}<Quit pids={pidsOf(f.app)} name={f.app} app={isApp(f.app)} />{/if}
                    {#if f.app && recordsApps}<Button onclick={() => nav.openApp(f.app ?? "")}>{t("diag.open_app", { app: f.app })}</Button>{/if}
                    {#if f.code === "disk_almost_full" || f.code === "drive_failing"}<Button onclick={() => nav.go("disk")}>{t("diag.open_disk")}</Button>{/if}
                    <Button onclick={() => ignore(f)}>{t("diag.ignore")}</Button>
                  </div>
                </div>
              </li>
            {/each}
          </ol>
        </Card>
      {/if}

      <div class="grid two">
        <Card title={t("diag.evidence")}>
          <dl>
            {#each d.evidence as e (e.metric)}
              <div>
                <dt class="sub">{t(`metric.${e.metric}`)}</dt>
                <dd class="num"><b>{evidence(e, e.now)}</b> {#if e.normal !== null}<span class="muted">{t("diag.usually", { value: evidence(e, e.normal) })}</span>{/if}</dd>
              </div>
            {/each}
          </dl>
          {#if d.learning}<p class="muted">{t("diag.learning")}</p>{/if}
          {#if !recordsApps}<p class="muted">{t("diag.no_apps")}</p>{/if}
        </Card>

        {#if chart && chart.times.length}
          <Card title={t("diag.chart")}>
            <LineChart times={chart.times} unit="percent" height={220} resolutionMs={chart.resolution} label={t("diag.chart")} fill={false} table={false}
              series={[
                { key: "now", label: t("diag.today"), color: C.cpu, values: chart.now },
                ...(hasUsual ? [{ key: "usual", label: t("diag.normal"), color: "var(--text-3)", values: chart.usual, dashed: true }] : []),
              ]} />
          </Card>
        {/if}
      </div>

      {#if predictions.length}
        <Card title={t("forecast.title")}>
          <dl>
            {#each predictions as p (p.key)}
              <div><dt>{p.text}</dt><dd class="muted">{p.note}</dd></div>
            {/each}
          </dl>
          <p class="muted">{t("forecast.caveat")}</p>
        </Card>
      {/if}
    {/if}
  </div>
</div>

<style>
  .summary { display: flex; align-items: center; gap: 14px; padding: 14px 16px; border-radius: 16px; border: 1px solid var(--line); background: var(--card); }
  .summary :global(svg) { color: var(--good); flex: none; }
  .summary div { display: flex; flex-direction: column; min-width: 0; }
  .summary b { font-size: 14px; }
  .summary.slow { border-color: color-mix(in srgb, var(--warn) 45%, transparent); background: color-mix(in srgb, var(--warn) 10%, var(--card)); }
  .summary.slow :global(svg) { color: var(--warn); }
  ol { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 14px; }
  li { display: flex; gap: 12px; }
  .n { width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center; flex: none; background: var(--card-2); border: 1px solid var(--line); font-size: 12px; font-weight: 600; }
  .body { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .buttons { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 4px; }
  .two { grid-template-columns: minmax(0, 1fr) minmax(0, 1.6fr); align-items: start; }
  @media (max-width: 1100px) { .two { grid-template-columns: 1fr; } }
  dl { margin: 0; display: flex; flex-direction: column; gap: 8px; }
  dl div { display: flex; justify-content: space-between; gap: 12px; }
  dd { margin: 0; text-align: right; }
  dd b { font-weight: 600; }
  p { margin: 12px 0 0; font-size: 12px; }
  .error { color: var(--bad); }
</style>
