<script lang="ts">
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import type { Display, GpuProcess } from "../../types.ts";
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
  import ViewHeader from "../layout/ViewHeader.svelte";

  const gpus = $derived(live.snapshot?.gpus ?? []);
  const series = $derived(live.series);

  let displays = $state.raw<Display[]>([]);
  let processes = $state.raw<GpuProcess[] | null>(null);

  onMount(() => {
    const read = async () => {
      try { processes = await (await getBackend()).gpuProcesses(); } catch { processes = null; }
    };
    void read();
    void getBackend().then((b) => b.connectedDisplays()).then((d) => (displays = d)).catch(() => {});
    const timer = setInterval(read, 2000);
    return () => clearInterval(timer);
  });

  const users = $derived((processes ?? []).slice(0, 6).map((p) => ({ key: String(p.pid), name: p.name, pid: p.pid, value: p.pct, text: `${fmt.num(p.pct, 1)}%` })));
</script>

<ViewHeader title={t("nav.gpu")} subtitle={gpus.map((g) => g.name).join(" · ")} />

<div class="scroll">
  <div class="stack">
    {#each gpus as g (g.name)}
      <Card title={g.name} icon="gpu">
        <div class="tiles">
          <StatTile label={t("gpu.usage")} value={fmt.percent(g.utilization_pct, 0)} tone={g.utilization_pct == null ? undefined : tone(loadLevel(g.utilization_pct))} />
          {#if g.memory_used != null}
            <StatTile label={t("gpu.memory")} value={fmt.bytes(g.memory_used)} hint={g.memory_total ? t("overview.vram", { used: fmt.percent((g.memory_used / g.memory_total) * 100, 0), total: fmt.bytes(g.memory_total) }) : t("gpu.shared")} />
          {/if}
          {#if g.renderer_pct != null}<StatTile label={t("gpu.renderer")} value={fmt.percent(g.renderer_pct, 0)} hint={t("gpu.renderer_hint")} />{/if}
          {#if g.tiler_pct != null}<StatTile label={t("gpu.tiler")} value={fmt.percent(g.tiler_pct, 0)} hint={t("gpu.tiler_hint")} />{/if}
          {#if g.core_clock_mhz != null}<StatTile label={t("gpu.core_clock")} value={fmt.freq(g.core_clock_mhz)} />{/if}
          {#if g.memory_clock_mhz != null}<StatTile label={t("gpu.memory_clock")} value={fmt.freq(g.memory_clock_mhz)} />{/if}
          {#if g.temperature_c != null}<StatTile label={t("gpu.temperature")} value={fmt.temp(g.temperature_c)} tone={g.temperature_c >= 90 ? "bad" : g.temperature_c >= 80 ? "warn" : "good"} />{/if}
          {#if g.power_w != null}<StatTile label={t("gpu.power")} value={fmt.watts(g.power_w)} />{/if}
          {#if g.fan_rpm != null}<StatTile label={t("gpu.fan")} value={fmt.rpm(g.fan_rpm)} />{/if}
        </div>
        <RangeLine values={series["gpu.utilization"] ?? []} unit="percent" />
      </Card>
    {/each}

    {#if gpus.length}
      <Card title={t("gpu.history")} icon="gpu">
        <LineChart times={live.times} height={220} unit="percent" legend={false} label={t("gpu.history")}
          series={[{ key: "gpu", label: t("gpu.usage"), color: C.gpu, values: series["gpu.utilization"] ?? [] }]} />
      </Card>
      <Details id="gpu">
      <div class="pair">
        {#if processes}
          <Card title={t("gpu.by_process")} icon="processes">
            {#if users.length}<Ranks items={users} color={C.gpu} />{:else}<p class="muted none">{t("gpu.idle")}</p>{/if}
          </Card>
        {/if}
        {#if displays.length}
          <Card title={t("gpu.displays")}>
            <table class="table">
              <thead><tr><th>{t("gpu.display")}</th><th>{t("gpu.resolution")}</th><th class="r">Hz</th><th>{t("gpu.connection")}</th></tr></thead>
              <tbody>
                {#each displays as d, i (i)}
                  <tr><td>{d.name}</td><td class="num">{d.pixels?.replace(" x ", " × ") ?? "–"}</td><td class="r num">{d.refresh_hz ? fmt.num(d.refresh_hz, 0) : "–"}</td><td>{d.connection === "internal" ? t("gpu.internal") : (d.connection ?? "–")}</td></tr>
                {/each}
              </tbody>
            </table>
          </Card>
        {/if}
      </div>
      {#if (series["gpu.temperature"] ?? []).some((v) => v !== null)}
        <Card title={t("gpu.temperature")} icon="sensors">
          <LineChart times={live.times} height={150} unit="celsius" legend={false} table={false} fill={false} label={t("gpu.temperature")}
            series={[{ key: "gt", label: t("gpu.temperature"), color: C.temperature, values: series["gpu.temperature"] ?? [] }]} />
        </Card>
      {/if}
      </Details>
    {/if}
  </div>
</div>

<style>
  .pair { display: grid; grid-template-columns: repeat(auto-fit, minmax(360px, 1fr)); gap: 14px; }
  .none { margin: 0; }
</style>
