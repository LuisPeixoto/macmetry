<script lang="ts">
  import { onMount } from "svelte";
  import { live } from "./lib/stores/live.svelte.ts";
  import { settings } from "./lib/stores/settings.svelte.ts";
  import { fmt } from "./lib/stores/fmt.svelte.ts";
  import { t } from "./lib/stores/i18n.svelte.ts";
  import { getBackend } from "./lib/api.ts";
  import { compactReadings } from "./lib/widgets.ts";

  onMount(() => {
    void settings.load();
    void live.start();
    return () => live.dispose();
  });

  const readings = $derived(live.snapshot ? compactReadings(live.snapshot, { t, fmt }) : []);
  const pinned = $derived(settings.value.compact_on_top);
  const pin = () => settings.update({ compact_on_top: !pinned });
  const close = async () => (await getBackend()).compactClose();
</script>

<main>
  <!-- Behind the buttons: the window is dragged by anywhere else on it. -->
  <div class="drag" data-tauri-drag-region></div>
  <div class="bar">
    <button type="button" aria-pressed={pinned} class:on={pinned} onclick={pin}>{t("compact.on_top")}</button>
    <button type="button" aria-label={t("compact.close")} onclick={close}>×</button>
  </div>
  <div class="readings">
    {#each readings as r (r.id)}
      <div>
        <div class="name">{r.name}</div>
        <div class="value num">{r.value}</div>
      </div>
    {/each}
  </div>
</main>

<style>
  main { position: relative; height: 100vh; padding: 6px 12px 10px; display: flex; flex-direction: column; justify-content: space-between; overflow: hidden; }
  .drag { position: absolute; inset: 0; cursor: grab; }
  .bar { display: flex; justify-content: flex-end; gap: 6px; }
  button { position: relative; height: 20px; padding: 0 8px; border-radius: 999px; border: 1px solid var(--line-2); background: transparent; color: var(--text-2); font: inherit; font-size: 11px; cursor: pointer; }
  button.on { background: color-mix(in srgb, var(--accent) 22%, transparent); color: var(--text); border-color: var(--accent); }
  .readings { display: flex; justify-content: space-between; gap: 8px; pointer-events: none; }
  .name { font-size: 11px; font-weight: 650; letter-spacing: 0.06em; color: var(--text-3); }
  .value { position: relative; font-size: 24px; font-weight: 660; letter-spacing: -0.02em; white-space: nowrap; }
</style>
