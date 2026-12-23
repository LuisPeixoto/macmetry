<script lang="ts">
  import { untrack } from "svelte";
  import { icons } from "../../stores/icons.svelte.ts";

  let { pid, name }: { pid: number; name: string } = $props();

  // Only the pid and name are dependencies: asking must not run again when another icon arrives.
  $effect(() => {
    const [p, n] = [pid, name];
    untrack(() => icons.want(p, n));
  });
  const url = $derived(icons.get(pid, name));
</script>

{#if url}
  <img src={url} alt="" width="20" height="20" />
{:else}
  <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
    <rect x="1.5" y="1.5" width="17" height="17" rx="4.5" />
    <path d="M6 8l2.5 2L6 12M10.5 12.5h3.5" />
  </svg>
{/if}

<style>
  img, svg { display: inline-block; flex: none; vertical-align: -5px; margin-right: 8px; }
  svg { fill: var(--card-2); stroke: var(--text-3); stroke-width: 1.3; stroke-linecap: round; stroke-linejoin: round; }
</style>
