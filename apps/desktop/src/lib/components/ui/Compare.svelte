<script lang="ts">
  // The last days beside the ones before them.
  import { getBackend } from "../../api.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { PeriodStats } from "../../types.ts";
  import Card from "./Card.svelte";
  import Segmented from "./Segmented.svelte";

  let days = $state("7");
  let sides = $state.raw<PeriodStats[]>([]);
  let error = $state("");

  $effect(() => {
    const chosen = Number(days);
    void getBackend().then((b) => b.compare(chosen)).then((found) => { if (chosen === Number(days)) { sides = found; error = ""; } }).catch((e) => (error = String(e)));
  });

  type Row = { key: string; pick: (s: PeriodStats) => number | null; show: (v: number) => string };
  const ROWS: Row[] = [
    { key: "cpu", pick: (s) => s.cpu_pct, show: (v) => fmt.percent(v) },
    { key: "memory", pick: (s) => s.memory_pct, show: (v) => fmt.percent(v) },
    { key: "power", pick: (s) => s.power_w, show: (v) => fmt.watts(v) },
    { key: "drain", pick: (s) => s.drain_pct_per_hour, show: (v) => `${fmt.num(v, 1)} %/h` },
    // A stretch nothing was recorded in says nothing about crashes either.
    { key: "crashes", pick: (s) => (s.minutes ? s.crashes : null), show: (v) => fmt.num(v, 0) },
    { key: "panics", pick: (s) => (s.minutes ? s.panics : null), show: (v) => fmt.num(v, 0) },
  ];
  /** Rows neither side has a value for are left out: this Mac does not report them. */
  const rows = $derived(sides.length === 2 ? ROWS.filter((r) => sides.some((s) => r.pick(s) !== null)) : []);
  function change(r: Row): string {
    const [before, after] = sides.map(r.pick);
    if (before === null || after === null) return "–";
    const difference = after - before;
    const size = r.show(Math.abs(difference));
    // A change too small to show is no change: not "+0%".
    if (size === r.show(0)) return t("compare.same");
    return `${difference > 0 ? "+" : "−"}${size}`;
  }
  const value = (r: Row, s: PeriodStats) => { const v = r.pick(s); return v === null ? "–" : r.show(v); };
</script>

<Card title={t("compare.title")}>
  {#snippet actions()}
    <Segmented label={t("compare.title")} value={days} onchange={(v) => (days = v)}
      options={["1", "7", "15"].map((d) => ({ value: d, label: t("compare.span", { n: Number(d) }) }))} />
  {/snippet}
  {#if error}<p class="muted" role="alert">{error}</p>{/if}
  {#if rows.length}
    <table>
      <thead><tr><th>{t("compare.measure")}</th><th>{t("compare.before")}</th><th>{t("compare.after")}</th><th>{t("compare.change")}</th></tr></thead>
      <tbody>
        {#each rows as r (r.key)}
          <tr><td>{t(`compare.row.${r.key}`)}</td><td class="num">{value(r, sides[0])}</td><td class="num">{value(r, sides[1])}</td><td class="num">{change(r)}</td></tr>
        {/each}
      </tbody>
    </table>
    <p class="muted">{t("compare.note")}</p>
  {:else if !error}
    <p class="muted">{t("timeline.none")}</p>
  {/if}
</Card>

<style>
  table { width: 100%; border-collapse: collapse; font-size: 12.5px; }
  th { text-align: right; font-size: 10.5px; font-weight: 650; letter-spacing: 0.05em; text-transform: uppercase; color: var(--text-3); padding: 0 0 8px 12px; }
  td { text-align: right; padding: 7px 0 7px 12px; border-top: 1px solid var(--line); }
  th:first-child, td:first-child { text-align: left; padding-left: 0; }
  p { margin: 10px 0 0; font-size: 12px; }
</style>
