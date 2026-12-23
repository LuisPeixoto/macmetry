<script lang="ts">
  import { onMount } from "svelte";
  import { getDisk } from "../../disk/api.ts";
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { C } from "../../colors.ts";
  import type { Growth } from "../../disk/types.ts";
  import Card from "../ui/Card.svelte";
  import DataTable from "../ui/DataTable.svelte";
  import type { Column } from "../../table.ts";
  import StatTile from "../ui/StatTile.svelte";
  import LineChart from "../charts/LineChart.svelte";

  const d = $derived(live.snapshot?.disks);
  const series = $derived(live.series);
  const read = $derived(d?.io.reduce((a, x) => a + x.read_bps, 0) ?? 0);
  const write = $derived(d?.io.reduce((a, x) => a + x.write_bps, 0) ?? 0);
  const ops = $derived(d?.io.reduce((a, x) => a + x.read_ops + x.write_ops, 0) ?? 0);

  let growth = $state.raw<Growth | null>(null);
  onMount(async () => {
    try { growth = await (await getDisk()).growth(); } catch (e) { store.error = String(e); }
  });
  const biggest = $derived(Math.max(1, ...(growth?.folders.map((f) => Math.abs(f.change)) ?? [])));
  const signed = (n: number) => `${n >= 0 ? "+" : "−"}${fmt.disk(Math.abs(n))}`;
  type Grown = Growth["folders"][number];
  const growthColumns = $derived<Column<Grown>[]>([
    { key: "path", label: t("disk.col.folder"), width: 420, grow: true, fixed: true, value: (f) => f.path },
    { key: "bar", label: t("disk.col.growth_bar"), width: 180, value: (f) => Math.abs(f.change), text: (f) => signed(f.change) },
    { key: "change", label: t("disk.col.change"), width: 110, right: true, value: (f) => f.change, text: (f) => signed(f.change) },
    { key: "size", label: t("disk.col.size"), width: 110, right: true, value: (f) => f.size, text: (f) => fmt.disk(f.size) },
  ]);
</script>

<div class="scroll">
  <div class="stack">
    {#if d}
      <Card title={t("disk.volumes")} icon="disk">
        <ul class="vols">
          {#each d.volumes as v (v.mount_point)}
            {@const pct = v.total ? ((v.total - v.free) / v.total) * 100 : 0}
            <li>
              <div class="line">
                <b>{v.name}</b>
                <span class="muted">{v.mount_point} · {v.fs_type}</span>
                <span class="sub num r">{t("overview.free_of", { free: fmt.disk(v.free), total: fmt.disk(v.total) })}</span>
              </div>
              <div class="meter"><i style="width:{pct}%;background:{pct >= 90 ? 'var(--bad)' : pct >= 75 ? 'var(--warn)' : 'var(--accent)'}"></i></div>
            </li>
          {/each}
        </ul>
      </Card>
    {/if}

    <Card title={growth ? t("disk.growth_title", { date: new Date(growth.since_ms).toLocaleDateString() }) : t("disk.growth_title", { date: "–" })} icon="history">
      {#if !settings.value.remember_scans}
        <p class="muted">{t("disk.growth_off")}</p>
      {:else if growth?.folders.length}
        <p class="muted">{t("disk.growth_total", { size: signed(growth.total_change) })}</p>
        <DataTable id="growth" columns={growthColumns} rows={growth.folders} rowKey={(f) => f.path} sort={{ key: "change", desc: true }}
          item={(f) => ({ path: f.path, size: f.size, name: f.path.slice(f.path.lastIndexOf("/") + 1) })} onopen={(f) => store.show(f.path)}>
          {#snippet cell(f, c)}
            {#if c.key === "bar"}
              <div class="meter"><i style="width:{(Math.abs(f.change) / biggest) * 100}%;background:{f.change >= 0 ? 'var(--accent)' : 'var(--good)'}"></i></div>
            {:else}
              {c.text ? c.text(f) : c.value(f)}
            {/if}
          {/snippet}
        </DataTable>
      {:else}
        <p class="muted">{t("disk.growth_none")}</p>
      {/if}
    </Card>

    {#if d}
      <Card title={t("disk.throughput")} icon="disk">
        <div class="tiles">
          <StatTile label={t("overview.read")} value={fmt.rate(read)} />
          <StatTile label={t("overview.write")} value={fmt.rate(write)} />
          <StatTile label={t("disk.ops")} value="{fmt.num(ops, 0)}/s" />
        </div>
        <LineChart times={live.times} height={200} unit="bytes_per_second" label={t("disk.throughput")}
          series={[
            { key: "r", label: t("overview.read"), color: C.diskRead, values: series["disk.read_bps"] ?? [] },
            { key: "w", label: t("overview.write"), color: C.diskWrite, values: series["disk.write_bps"] ?? [] },
          ]} />
      </Card>

      {#if d.io.length}
        <Card title={t("disk.physical")} icon="disk">
          <table class="table">
            <thead><tr><th>{t("disk.device")}</th><th class="r">{t("overview.read")}</th><th class="r">{t("overview.write")}</th><th class="r">{t("disk.ops")}</th></tr></thead>
            <tbody>
              {#each d.io as x (x.name)}
                <tr><td>{x.name}</td><td class="r num">{fmt.rate(x.read_bps)}</td><td class="r num">{fmt.rate(x.write_bps)}</td><td class="r num">{fmt.num(x.read_ops + x.write_ops, 0)}/s</td></tr>
              {/each}
            </tbody>
          </table>
        </Card>
      {/if}
    {/if}
  </div>
</div>

<style>
  .vols { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 16px; }
  .line { display: flex; align-items: baseline; gap: 10px; margin-bottom: 7px; flex-wrap: wrap; }
  .r { margin-left: auto; }
  p { margin: 0 0 8px; }
</style>
