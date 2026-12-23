<script lang="ts">
  // "min · avg · max · direction" of a live series, in small text under or beside a number.
  import { range } from "../../range.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { Unit } from "../../types.ts";

  let { values, unit, floor = 0 }: { values: readonly (number | null)[]; unit: Unit; floor?: number } = $props();
  const r = $derived(range(values, floor));
</script>

{#if r}
  <span class="range muted num" title={t("range.title")}>
    {t("range.min")} {fmt.value(unit, r.min)} · {t("range.avg")} {fmt.value(unit, r.avg)} · {t("range.max")} {fmt.value(unit, r.max)}{r.trend ? ` · ${t(`range.trend.${r.trend}`)}` : ""}
  </span>
{/if}

<style>
  .range { font-size: 12px; line-height: 1.35; }
</style>
