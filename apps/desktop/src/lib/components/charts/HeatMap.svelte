<script lang="ts">
  // One row per core, one square per minute; the stronger the colour, the busier the core.
  import { heatRows } from "../../heat.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { C } from "../../colors.ts";
  import type { HeatColumn } from "../../types.ts";

  let { columns, names, now, label }: { columns: HeatColumn[]; names: string[]; now: number; label: string } = $props();
  const rows = $derived(heatRows(columns, now));
  const average = (row: (number | null)[]) => {
    const known = row.filter((v): v is number => v !== null);
    return known.length ? known.reduce((a, v) => a + v, 0) / known.length : null;
  };
</script>

<div class="map" role="img" aria-label={label}>
  {#each rows as row, core (core)}
    <div class="row" title="{names[core] ?? core}: {fmt.percent(average(row), 0)}">
      <span class="muted">{names[core] ?? core}</span>
      {#each row as v, i (i)}
        <i class:none={v === null} style={v === null ? "" : `background:color-mix(in srgb, ${C.cpu} ${Math.round(8 + v * 0.92)}%, transparent)`}></i>
      {/each}
    </div>
  {/each}
</div>

<style>
  .map { display: flex; flex-direction: column; gap: 2px; }
  .row { display: grid; grid-template-columns: 32px repeat(60, 1fr); gap: 1px; align-items: center; }
  span { font-size: 10.5px; }
  i { height: 11px; border-radius: 2px; }
  .none { background: var(--card-2); }
</style>
