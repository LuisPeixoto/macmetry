<script lang="ts">
  import { live } from "../../stores/live.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { C } from "../../colors.ts";
  import type { SensorKind, Temperature } from "../../types.ts";
  import Card from "../ui/Card.svelte";
  import Details from "../ui/Details.svelte";
  import StatTile from "../ui/StatTile.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import LineChart from "../charts/LineChart.svelte";
  import StackedBar from "../charts/StackedBar.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";

  const s = $derived(live.snapshot);
  const series = $derived(live.series);
  const KINDS: SensorKind[] = ["cpu", "gpu", "memory", "storage", "battery", "ambient", "power", "other"];
  const groups = $derived(
    KINDS.map((kind) => ({ kind, items: (s?.sensors?.temperatures ?? []).filter((x) => x.kind === kind).sort((a, b) => b.celsius - a.celsius) })).filter((g) => g.items.length),
  );
  const heat = (c: number) => (c >= 95 ? "var(--bad)" : c >= 80 ? "var(--warn)" : "var(--s8)");
  const hottest = $derived(s?.sensors?.temperatures.reduce<Temperature | null>((a, x) => (!a || x.celsius > a.celsius ? x : a), null) ?? null);
  const power = $derived(s?.power);
  const powerSegments = $derived(
    power
      ? ([["cpu", power.cpu_w, "var(--s1)"], ["gpu", power.gpu_w, "var(--s3)"], ["ane", power.ane_w, "var(--s7)"], ["dram", power.dram_w, "var(--s4)"]] as const)
          .filter(([, w]) => w != null && w > 0)
          .map(([k, w, color]) => ({ label: t(`sensors.power.${k}`), value: w as number, color, text: fmt.watts(w) }))
      : [],
  );
  const has = (key: string) => (series[key] ?? []).some((v) => v !== null);
  const together = $derived([
    { key: "temp.max", unit: "celsius" as const, color: C.temperature },
    { key: "fan.rpm", unit: "rpm" as const, color: C.fan },
    { key: "cpu.total", unit: "percent" as const, color: C.cpu },
  ].filter((m) => has(m.key)));
  const electrical = $derived([
    ...(s?.sensors?.voltages ?? []).map((e) => ({ ...e, text: `${fmt.num(e.value, 2)} V` })),
    ...(s?.sensors?.currents ?? []).map((e) => ({ ...e, text: `${fmt.num(e.value, 2)} A` })),
  ]);
  const nothing = $derived(!s?.sensors && !s?.power && !s?.thermal_pressure);
</script>

<ViewHeader title={t("nav.sensors")} subtitle={t("sensors.subtitle")} />

<div class="scroll">
  {#if nothing}
    <EmptyState icon="sensors" title={t("sensors.none")} text={t("sensors.none_text")} />
  {:else}
    <div class="stack">
      <Card>
        <div class="tiles">
          {#if s?.thermal_pressure}
            <StatTile label={t("thermal.title")} value={t(`thermal.${s.thermal_pressure}`)} tone={s.thermal_pressure === "nominal" ? "good" : s.thermal_pressure === "moderate" ? "warn" : "bad"} hint={t(`sensors.thermal_hint.${s.thermal_pressure}`)} />
          {/if}
          {#if hottest}<StatTile label={t("overview.hottest")} value={fmt.temp(hottest.celsius)} hint={hottest.label} tone={hottest.celsius >= 95 ? "bad" : hottest.celsius >= 80 ? "warn" : "good"} />{/if}
          {#if s?.sensors?.fans.length}<StatTile label={t("overview.fan")} value={fmt.rpm(Math.max(...s.sensors.fans.map((f) => f.rpm)))} />{/if}
          {#if power?.cpu_w != null}<StatTile label={t("overview.cpu_power")} value={fmt.watts(power.cpu_w)} />{/if}
          {#if power?.system_w != null}<StatTile label={t("metric.power.system")} value={fmt.watts(power.system_w)} />{/if}
        </div>
      </Card>

      {#if s?.sensors?.fans.length}
        <Card title={t("sensors.fans")} icon="fan">
          <ul class="list">
            {#each s.sensors.fans as f (f.index)}
              <li>
                <span>{f.label}</span>
                <span class="meter"><i style="width:{f.max_rpm ? Math.min(100, (f.rpm / f.max_rpm) * 100) : 0}%;background:{C.fan}"></i></span>
                <b class="num">{fmt.rpm(f.rpm)}</b>
                <span class="muted num">{f.max_rpm ? `max ${fmt.rpm(f.max_rpm)}` : ""}</span>
              </li>
            {/each}
          </ul>
        </Card>
      {/if}

      {#each groups as g (g.kind)}
        <Card title={t(`sensors.kind.${g.kind}`)} icon="sensors">
          <ul class="list temps">
            <li class="head muted"><span></span><span></span><span>{t("sensors.now")}</span><span>{t("sensors.min")}</span><span>{t("sensors.max")}</span></li>
            {#each g.items as x (x.key)}
              {@const range = live.temperatureRange[x.key]}
              <li>
                <span class="name" title={x.key}>{x.label}</span>
                <span class="meter"><i style="width:{Math.min(100, (x.celsius / 110) * 100)}%;background:{heat(x.celsius)}"></i></span>
                <b class="num">{fmt.temp(x.celsius)}</b>
                <span class="muted num">{range ? fmt.temp(range.min) : "–"}</span>
                <span class="muted num">{range ? fmt.temp(range.max) : "–"}</span>
              </li>
            {/each}
          </ul>
        </Card>
      {/each}

      <Details id="sensors">
      {#if together.length}
        <Card title={t("sensors.together")} icon="sensors">
          {#each together as m (m.key)}
            <p class="muted chart-name">{t(`metric.${m.key}`)}</p>
            <LineChart times={live.times} height={96} unit={m.unit} legend={false} table={false} label={t(`metric.${m.key}`)}
              series={[{ key: m.key, label: t(`metric.${m.key}`), color: m.color, values: series[m.key] ?? [] }]} />
          {/each}
        </Card>
      {/if}

      {#if powerSegments.length}
        <Card title={t("sensors.power")} icon="bolt">
          <StackedBar segments={powerSegments} />
        </Card>
      {/if}

      {#if electrical.length}
        <Card title={t("sensors.electrical")} icon="bolt">
          <ul class="list">
            {#each electrical as e (e.key)}
              <li><span class="name" title={e.key}>{e.label}</span><span></span><b class="num">{e.text}</b><span></span></li>
            {/each}
          </ul>
        </Card>
      {/if}
      </Details>
    </div>
  {/if}
</div>

<style>
  .list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 10px; }
  li { display: grid; grid-template-columns: minmax(130px, 1.2fr) minmax(80px, 3fr) 80px 110px; align-items: center; gap: 14px; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  b { text-align: right; font-weight: 600; }
  .muted { text-align: right; font-size: 12px; }
  .temps li { grid-template-columns: minmax(130px, 1.2fr) minmax(60px, 3fr) 70px 70px 70px; }
  .head span { text-align: right; }
  .chart-name { text-align: left; margin: 8px 0 2px; }
</style>
