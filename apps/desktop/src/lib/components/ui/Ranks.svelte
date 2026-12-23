<script lang="ts">
  // The few that lead by one measure, each with a bar.
  import AppIcon from "./AppIcon.svelte";

  export interface Rank { key: string; name: string; pid: number; value: number; text: string }
  let { items, color, onopen }: { items: Rank[]; color: string; onopen?: (item: Rank) => void } = $props();
  const top = $derived(Math.max(1e-9, ...items.map((i) => i.value)));
</script>

<ul>
  {#each items as item (item.key)}
    <li>
      <span class="name" title={item.name}>
        <AppIcon pid={item.pid} name={item.name} />
        {#if onopen}<button type="button" onclick={() => onopen(item)}>{item.name}</button>{:else}{item.name}{/if}
      </span>
      <span class="meter"><i style="width:{(item.value / top) * 100}%;background:{color}"></i></span>
      <b class="num">{item.text}</b>
    </li>
  {/each}
</ul>

<style>
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 9px; }
  li { display: grid; grid-template-columns: minmax(130px, 1.3fr) minmax(60px, 2fr) 90px; align-items: center; gap: 14px; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  button { border: 0; background: transparent; padding: 0; font: inherit; color: inherit; cursor: pointer; }
  button:hover { text-decoration: underline; }
  b { text-align: right; font-weight: 600; }
</style>
