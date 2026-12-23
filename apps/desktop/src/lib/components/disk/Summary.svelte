<script lang="ts">
  // The essentials above the tabs: what is free, how the disk answers, what was written. The rest is under Details.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { midnight } from "../../app.ts";
  import { C } from "../../colors.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { nav } from "../../stores/nav.svelte.ts";
  import type { DiskSummary } from "../../types.ts";
  import LineChart from "../charts/LineChart.svelte";
  import Card from "../ui/Card.svelte";
  import Details from "../ui/Details.svelte";
  import Ranks from "../ui/Ranks.svelte";
  import StatTile from "../ui/StatTile.svelte";

  let summary = $state.raw<DiskSummary | null>(null);
  const offset = -new Date().getTimezoneOffset() * 60_000;

  onMount(() => {
    const load = async () => {
      try { summary = await (await getBackend()).diskSummary(offset, midnight(Date.now())); } catch { /* the tabs still work */ }
    };
    void load();
    const timer = setInterval(load, 60_000);
    return () => clearInterval(timer);
  });

  const startup = $derived(live.snapshot?.disks?.volumes.find((v) => v.mount_point === "/"));
  const io = $derived(live.snapshot?.disks?.io ?? []);
  /** The worst of the disks, so a slow one is not hidden behind an idle one. */
  const worst = (of: (d: (typeof io)[number]) => number | null) => io.map(of).reduce<number | null>((a, v) => (v === null ? a : Math.max(a ?? 0, v)), null);
  const latency = $derived(worst((d) => (d.read_latency_ms === null && d.write_latency_ms === null ? null : Math.max(d.read_latency_ms ?? 0, d.write_latency_ms ?? 0))));
  const queue = $derived(worst((d) => d.queue_depth));
  const health = $derived(live.snapshot?.drive_health);

  const today = $derived(Math.floor((Date.now() + offset) / 86400_000));
  const writtenToday = $derived(summary?.days.find((d) => d.day === today)?.bytes ?? null);
  const days = $derived(summary?.days.slice(-30) ?? []);
  const apps = $derived((summary?.apps ?? []).filter((a) => a.written_bytes > 0).map((a) => ({ key: a.name, name: a.name, pid: live.processes.find((p) => p.app === a.name)?.pid ?? -1, value: a.written_bytes, text: fmt.disk(a.written_bytes) })));
</script>

<div class="summary">
  <div class="tiles">
    {#if startup}<Card><StatTile label={t("disk.free")} value={fmt.disk(startup.free)} hint={summary?.purgeable ? t("disk.purgeable", { size: fmt.disk(summary.purgeable) }) : startup.name} /></Card>{/if}
    <Card><StatTile label={t("disk.latency")} value={latency === null ? "–" : `${fmt.num(latency, 1)} ms`} hint={queue === null ? undefined : t("disk.queue", { n: fmt.num(queue, 1) })} /></Card>
    <Card><StatTile label={t("disk.written_today")} value={writtenToday === null ? "–" : fmt.disk(writtenToday)} hint={t("disk.written_hint")} /></Card>
    {#if health && (health.failing || health.worst_used_pct !== null)}
      <Card><StatTile label={t("disk.health_tile")} value={health.failing ? t("disk.health_failing", { n: health.failing }) : `${fmt.num(health.worst_used_pct)}%`}
        hint={health.hottest_c === null ? t("disk.health_hint") : `${t("disk.health_hint")} · ${fmt.temp(health.hottest_c)}`} tone={health.failing ? "bad" : undefined} /></Card>
    {/if}
  </div>

  <Details id="disk">
    <div class="pair">
      {#if days.length > 1}
        <Card title={t("disk.per_day")}>
          <LineChart times={days.map((d) => d.day * 86400_000 - offset + 43200_000)} unit="bytes" height={150} legend={false} table={false} resolutionMs={86400_000} label={t("disk.per_day")}
            stamp={(ms) => new Date(ms).toLocaleDateString(undefined, { day: "2-digit", month: "2-digit" })}
            series={[{ key: "written", label: t("disk.per_day"), color: C.diskWrite, values: days.map((d) => d.bytes) }]} />
        </Card>
      {/if}
      {#if apps.length}
        <Card title={t("disk.by_app")}><Ranks items={apps} color={C.diskWrite} onopen={(i) => nav.openApp(i.name)} /></Card>
      {/if}
    </div>
    {#if summary?.snapshots}
      <p class="muted">{summary.snapshots.count ? t("disk.snapshots", { n: summary.snapshots.count, oldest: summary.snapshots.oldest ?? "", newest: summary.snapshots.newest ?? "" }) : t("disk.no_snapshots")}</p>
    {/if}
  </Details>
</div>

<style>
  .summary { padding: 0 28px 10px; display: flex; flex-direction: column; gap: 6px; max-height: 55vh; overflow: auto; flex: none; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(160px, 1fr)); gap: 12px; }
  .pair { display: grid; grid-template-columns: repeat(auto-fit, minmax(340px, 1fr)); gap: 14px; }
  p { margin: 0; font-size: 12px; }
</style>
