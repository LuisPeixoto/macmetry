<script lang="ts">
  // Everything about one app on one page: what it uses now, what it used, its processes and whether it keeps growing.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { appStep, midnight, onGrid, since } from "../../app.ts";
  import { C } from "../../colors.ts";
  import { duration } from "../../format.ts";
  import { rowsFor } from "../../processes.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { nav } from "../../stores/nav.svelte.ts";
  import { watchAllProcesses } from "../../stores/processes.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import { signatures } from "../../stores/signatures.svelte.ts";
  import type { AppGrowth, AppPoint } from "../../types.ts";
  import LineChart from "../charts/LineChart.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";
  import Quit from "../processes/Quit.svelte";
  import AppIcon from "../ui/AppIcon.svelte";
  import Card from "../ui/Card.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import Select from "../ui/Select.svelte";
  import StatTile from "../ui/StatTile.svelte";

  const DAY = 86400_000;
  const POINTS = 360;
  /** Growth is looked for over this long. */
  const GROWTH_MS = 4 * 3600_000;

  let span = $state<"day" | "month">("day");
  let history = $state.raw<AppPoint[]>([]);
  let today = $state.raw<AppPoint[]>([]);
  let growth = $state.raw<AppGrowth | null>(null);
  let until = $state(Date.now());
  let error = $state("");

  onMount(watchAllProcesses);

  const running = $derived(rowsFor(live.processes, "apps").filter((r) => r.lead.app).sort((a, b) => a.name.localeCompare(b.name)));
  const name = $derived(nav.app);
  const row = $derived(running.find((r) => r.lead.app === name) ?? null);
  const processes = $derived(
    live.processes.filter((p) => p.app === name).sort((a, b) => b.memory_bytes - a.memory_bytes),
  );
  const rangeMs = $derived(span === "day" ? DAY : 30 * DAY);
  const options = $derived([
    ...(name && !row ? [{ value: name, label: name }] : []),
    ...running.map((r) => ({ value: r.lead.app!, label: r.name })),
  ]);

  async function load(app: string, range: number) {
    try {
      const backend = await getBackend();
      const now = Date.now();
      const [series, sinceMidnight, growing] = await Promise.all([
        backend.appHistory(app, now - range, now, POINTS),
        backend.appHistory(app, midnight(now), now + 1, 288),
        backend.appGrowth(now - GROWTH_MS, now),
      ]);
      if (app !== nav.app) return;
      [history, today, until, error] = [series, sinceMidnight, now, ""];
      growth = growing.find((g) => g.name === app) ?? null;
    } catch (e) {
      error = String(e);
    }
  }

  // A new row appears every five minutes; looking once a minute is enough.
  $effect(() => {
    const [app, range] = [name, rangeMs];
    history = [];
    today = [];
    growth = null;
    if (!app) return;
    void load(app, range);
    const timer = setInterval(() => load(app, range), 60_000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    if (row) signatures.want(row.lead.pid, row.lead.name);
  });

  const grid = $derived(onGrid(history, until, appStep(until - rangeMs, until, POINTS)));
  const step = $derived(appStep(until - rangeMs, until, POINTS));
  const peak = $derived(history.length ? Math.max(row?.memory_bytes ?? 0, ...history.map((p) => p.memory_max)) : null);
  const bytes = $derived(since(today, 0));
  const counted = $derived(today.filter((p) => p.energy_j !== null));
  const joules = $derived(counted.reduce((a, p) => a + (p.energy_j ?? 0), 0));
  const recording = $derived(settings.value.record_history && settings.value.record_apps);
  const top = $derived(Math.max(1, ...processes.map((p) => p.memory_bytes)));

  const about = $derived.by(() => {
    if (!row) return name ? t("app.not_running") : t("app.choose_text");
    const signer = signatures.get(row.lead.pid, row.lead.name);
    const parts = [];
    if (row.started_ms) parts.push(t("app.open_for", { time: duration(Math.max(0, (live.snapshot?.timestamp_ms ?? 0) - row.started_ms) / 1000) }));
    // Only a developer or Apple is someone who signed it; the other kinds are a state, said as it is.
    if (signer?.kind === "developer") parts.push(t("app.signed_by", { who: signer.name }));
    else if (signer?.kind === "apple") parts.push(t("app.signed_by", { who: t("proc.signer.apple") }));
    else if (signer) parts.push(t(`proc.signer.${signer.kind}`));
    return parts.join(" · ");
  });
</script>

<ViewHeader title={name ?? t("nav.app")} subtitle={about}>
  {#snippet actions()}
    {#if options.length}
      <Select label={t("app.choose")} value={name ?? ""} options={name ? options : [{ value: "", label: t("app.choose") }, ...options]} onchange={(v: string) => v && nav.openApp(v)} />
    {/if}
    <Segmented label={t("app.range")} value={span} options={[{ value: "day", label: t("app.day") }, { value: "month", label: t("app.month") }]} onchange={(v) => (span = v)} />
  {/snippet}
</ViewHeader>

<div class="scroll">
<div class="stack">
  {#if !name}
    <EmptyState icon="app" title={t("app.choose_text")} />
  {:else}
    <div class="tiles">
      <Card><StatTile label={t("app.cpu_now")} value={row ? `${fmt.num(row.cpu_pct, 1)}%` : "–"} /></Card>
      <Card><StatTile label={t("app.memory_now")} value={row ? fmt.bytes(row.memory_bytes) : "–"} hint={peak === null ? undefined : t("app.peak", { value: fmt.bytes(peak) })} /></Card>
      <Card><StatTile label={t("app.written_today")} value={today.length ? fmt.disk(bytes.written) : "–"} /></Card>
      <Card><StatTile label={t("app.read_today")} value={today.length ? fmt.disk(bytes.read) : "–"} /></Card>
      {#if row && row.power_w !== null}<Card><StatTile label={t("app.power_now")} value={fmt.watts(row.power_w)} /></Card>{/if}
      {#if counted.length}<Card><StatTile label={t("app.energy_today")} value={fmt.energy(joules)} /></Card>{/if}
    </div>

    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if !history.length}
      <Card><p class="muted">{t(recording ? "app.no_history" : "app.not_recording")}</p></Card>
    {:else}
      <div class="charts">
        <Card title={t("app.cpu_over")}>
          <LineChart times={grid.times} unit="percent" height={180} resolutionMs={step} label={t("app.cpu_over")}
            series={[{ key: "cpu", label: t("proc.cpu"), color: C.cpu, values: grid.points.map((p) => p?.cpu_avg ?? null), band: { min: grid.points.map((p) => p?.cpu_avg ?? null), max: grid.points.map((p) => p?.cpu_max ?? null) } }]} />
        </Card>
        <Card title={t("app.memory_over")}>
          <LineChart times={grid.times} unit="bytes" height={180} resolutionMs={step} label={t("app.memory_over")}
            series={[{ key: "memory", label: t("proc.memory"), color: C.memory, values: grid.points.map((p) => p?.memory_avg ?? null) }]} />
        </Card>
        <Card title={t("app.disk_over")}>
          <LineChart times={grid.times} unit="bytes" height={180} resolutionMs={step} label={t("app.disk_over")} fill={false}
            series={[
              { key: "read", label: t("proc.read"), color: C.diskRead, values: grid.points.map((p) => p?.read_bytes ?? null) },
              { key: "write", label: t("proc.write"), color: C.diskWrite, values: grid.points.map((p) => p?.written_bytes ?? null) },
            ]} />
        </Card>
      </div>
      <p class="note muted">{t("app.note")}</p>
    {/if}

    {#if growth}
      <Card title={t("app.attention")}>
        <p>{t("app.growing", { amount: fmt.bytes(growth.growth_bytes), hours: GROWTH_MS / 3600_000 })}</p>
      </Card>
    {/if}

    {#if processes.length}
      <Card title={t("app.processes")}>
        <ul>
          {#each processes as p (p.pid)}
            <li>
              <span class="name" title={p.name}><AppIcon pid={p.pid} name={p.name} />{p.name}</span>
              <span class="meter"><i style="width:{(p.memory_bytes / top) * 100}%;background:{C.memory}"></i></span>
              <b class="num">{fmt.bytes(p.memory_bytes)}</b>
            </li>
          {/each}
        </ul>
        {#key name}<Quit pids={processes.map((p) => p.pid)} name={name} app />{/key}
      </Card>
    {/if}
  {/if}
</div>
</div>

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 14px; }
  .charts { display: grid; grid-template-columns: repeat(auto-fit, minmax(380px, 1fr)); gap: 14px; }
  ul { list-style: none; margin: 0 0 12px; padding: 0; display: flex; flex-direction: column; gap: 9px; }
  li { display: grid; grid-template-columns: minmax(140px, 1.3fr) minmax(60px, 2fr) 90px; align-items: center; gap: 14px; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  b { text-align: right; font-weight: 600; }
  p { margin: 0; }
  .note { font-size: 12px; margin: 0 4px; }
  .error { color: var(--bad); }
</style>
