<script lang="ts">
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { midnight } from "../../app.ts";
  import { duration } from "../../format.ts";
  import { limitedMs } from "../../heat.ts";
  import { rowsFor } from "../../processes.ts";
  import { leaders } from "../../ranks.ts";
  import { watchAllProcesses } from "../../stores/processes.ts";
  import type { HeatColumn } from "../../types.ts";
  import HeatMap from "../charts/HeatMap.svelte";
  import RangeLine from "../ui/RangeLine.svelte";
  import Ranks from "../ui/Ranks.svelte";
  import { live } from "../../stores/live.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { C, tone } from "../../colors.ts";
  import { loadLevel } from "../../chart.ts";
  import Card from "../ui/Card.svelte";
  import Details from "../ui/Details.svelte";
  import StatTile from "../ui/StatTile.svelte";
  import LineChart from "../charts/LineChart.svelte";
  import CoreBars from "../charts/CoreBars.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";

  const cpu = $derived(live.snapshot?.cpu);
  const sys = $derived(live.info?.system);
  const series = $derived(live.series);
  const subtitle = $derived(
    sys?.performance_cores != null
      ? t("cpu.subtitle_silicon", { p: sys.performance_cores, e: sys.efficiency_cores ?? 0 })
      : t("cpu.subtitle_intel", { cores: sys?.physical_cores ?? 0, threads: sys?.logical_cores ?? 0 }),
  );
  const groups = $derived.by(() => {
    if (!cpu) return [];
    const kinds = [...new Set(cpu.cores.map((c) => c.kind))];
    if (kinds.length <= 1) return [{ title: t("cpu.cores"), cores: cpu.cores, cluster: null }];
    return (["performance", "efficiency"] as const)
      .filter((k) => kinds.includes(k))
      .map((k) => ({
        title: t(`cpu.${k}`),
        cores: cpu.cores.filter((c) => c.kind === k),
        cluster: cpu.clusters.find((c) => c.name.toLowerCase() === k) ?? null,
      }));
  });

  let heat = $state.raw<HeatColumn[]>([]);
  let limited = $state<number | null>(null);
  let now = $state(Date.now());

  async function load() {
    try {
      const backend = await getBackend();
      const at = Date.now();
      const [columns, thermal] = await Promise.all([backend.coreHeat(), backend.queryHistory(["thermal.pressure"], midnight(at), at, 1440)]);
      [heat, limited, now] = [columns, limitedMs(thermal[0]), at];
    } catch { /* without a history the rest of the page still shows */ }
  }

  onMount(() => {
    const stop = watchAllProcesses();
    void load();
    const timer = setInterval(load, 15_000);
    return () => { clearInterval(timer); stop(); };
  });

  const apps = $derived(rowsFor(live.processes, "apps"));
  const busiest = $derived(leaders(apps, (r) => r.cpu_pct, (v) => `${fmt.num(v, 1)}%`));
  const wakers = $derived(leaders(apps, (r) => r.wakeups_per_s, (v) => `${fmt.num(v)}/s`));
  /** P1, E1… where the cores differ, otherwise numbered. */
  const names = $derived.by(() => {
    const seen: Record<string, number> = {};
    return (cpu?.cores ?? []).map((c) => {
      const letter = c.kind === "performance" ? "P" : c.kind === "efficiency" ? "E" : "";
      seen[letter] = (seen[letter] ?? 0) + 1;
      return `${letter}${seen[letter]}`;
    });
  });
</script>

<ViewHeader title={t("nav.cpu")} {subtitle} />

<div class="scroll">
  {#if cpu}
    <div class="stack">
      <Card>
        <div class="tiles">
          <StatTile label={t("cpu.usage")} value={fmt.percent(cpu.total_pct, 1)} tone={tone(loadLevel(cpu.total_pct))} hint="{t('cpu.user')} {fmt.percent(cpu.user_pct, 1)} · {t('cpu.system')} {fmt.percent(cpu.system_pct, 1)}" />
          <StatTile label={t("cpu.load")} value={fmt.num(cpu.load_average[0], 2)} hint="{fmt.num(cpu.load_average[0], 2)} · {fmt.num(cpu.load_average[1], 2)} · {fmt.num(cpu.load_average[2], 2)} ({t('cpu.load_hint')})" />
          {#if cpu.frequency_mhz}
            <StatTile label={t("cpu.frequency")} value={fmt.freq(cpu.frequency_mhz)} hint={cpu.frequency_is_measured ? t("cpu.freq_measured") : t("cpu.freq_nominal")} />
          {/if}
          {#if live.snapshot?.thermal_pressure}
            <StatTile label={t("thermal.title")} value={t(`thermal.${live.snapshot.thermal_pressure}`)} tone={live.snapshot.thermal_pressure === "nominal" ? "good" : live.snapshot.thermal_pressure === "moderate" ? "warn" : "bad"} />
          {/if}
          {#if limited !== null}
            <StatTile label={t("cpu.limited")} value={duration(limited / 1000)} tone={limited ? "warn" : "good"} hint={t("cpu.limited_hint")} />
          {/if}
        </div>
        <RangeLine values={series["cpu.total"] ?? []} unit="percent" />
      </Card>

      <Card title={t("cpu.history")} icon="cpu">
        <LineChart times={live.times} height={230} unit="percent" label={t("cpu.history")}
          series={[
            { key: "total", label: t("cpu.usage"), color: C.cpu, values: series["cpu.total"] ?? [] },
            { key: "system", label: t("cpu.system"), color: C.cpuSystem, values: series["cpu.system"] ?? [] },
          ]} />
      </Card>

      {#each groups as g (g.title)}
        <Card title={g.title} icon="cpu">
          {#snippet actions()}
            {#if g.cluster}
              <span class="sub num">{t("cpu.usage")} <b>{fmt.percent(g.cluster.usage_pct, 1)}</b>{g.cluster.frequency_mhz ? ` · ${fmt.freq(g.cluster.frequency_mhz)}` : ""}</span>
            {/if}
          {/snippet}
          <CoreBars cores={g.cores} />
        </Card>
      {/each}

      <Details id="cpu">
      {#if heat.length}
        <Card title={t("cpu.heat")}>
          <HeatMap columns={heat} {names} {now} label={t("cpu.heat")} />
          <p class="muted hint">{t("cpu.heat_hint")}</p>
        </Card>
      {/if}

      <div class="pair">
        <Card title={t("cpu.busiest")} icon="processes"><Ranks items={busiest} color={C.cpu} /></Card>
        <Card title={t("cpu.wakers")}><Ranks items={wakers} color={C.cpuSystem} /></Card>
      </div>
      </Details>
    </div>
  {/if}
</div>

<style>
  b { color: var(--text); font-weight: 600; }
  .pair { display: grid; grid-template-columns: repeat(auto-fit, minmax(360px, 1fr)); gap: 14px; }
  .hint { font-size: 12px; margin: 8px 0 0; }
</style>
