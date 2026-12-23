<script lang="ts">
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  let { path, note = "" }: { path: string; note?: string } = $props();
  const at = $derived(path.lastIndexOf("/"));
</script>

<button type="button" title={path} onclick={() => store.show(path)}>
  <span class="name">{path.slice(at + 1)}</span>
  <span class="muted folder">{path.slice(0, at) || "/"}{note ? ` · ${note}` : ""}</span>
</button>

<style>
  button { display: block; width: 100%; border: 0; background: transparent; padding: 0; text-align: left; cursor: pointer; }
  span { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name { font-weight: 550; }
  .folder { font-size: 11px; }
</style>
