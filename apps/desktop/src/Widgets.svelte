<script lang="ts">
  import { onMount } from "svelte";
  import { live } from "./lib/stores/live.svelte.ts";
  import { settings } from "./lib/stores/settings.svelte.ts";
  import { fmt } from "./lib/stores/fmt.svelte.ts";
  import { t } from "./lib/stores/i18n.svelte.ts";
  import { getBackend } from "./lib/api.ts";
  import { widgetCards } from "./lib/widgets.ts";

  let unlocked = $state(false);
  let usual = $state<number | null>(null);

  // What is usual changes by the hour, so it is asked for now and then.
  const readUsual = async () => {
    try { usual = (await (await getBackend()).usual("cpu.total", [Date.now()]))[0] ?? null; } catch { usual = null; }
  };

  onMount(() => {
    void settings.load();
    void live.start();
    void readUsual();
    const timer = setInterval(readUsual, 10 * 60_000);
    let stop = () => {};
    void (async () => {
      const backend = await getBackend();
      unlocked = await backend.widgetsUnlocked();
      stop = await backend.onWidgetsUnlocked((v) => (unlocked = v));
    })();
    return () => { clearInterval(timer); stop(); live.dispose(); };
  });

  const cards = $derived(live.snapshot ? widgetCards(live.snapshot, settings.value.widgets, usual, { t, fmt }) : []);
  const lock = async () => (await getBackend()).widgetsMove(false);
</script>

<main class:unlocked>
  <div class="bar">
    {#if unlocked}
      <span>{t("widgets.drag")}</span>
      <button type="button" onclick={lock}>{t("widgets.lock")}</button>
    {/if}
  </div>
  <div class="grid">
    {#each cards as card (card.id)}
      {@const [amount, unit] = card.value.split(/\s(?=[^\d\s]+$)/)}
      <section>
        <div class="name">{card.name}</div>
        <div class="value num">{amount}{#if unit}<small>{unit}</small>{/if}</div>
        <!-- Kept when empty, so the values of all cards line up. -->
        <div class="note">{card.note ?? "\u00a0"}</div>
      </section>
    {/each}
  </div>
  <!-- Over the cards, so they can be dragged by any of them. -->
  {#if unlocked}<div class="drag" data-tauri-drag-region></div>{/if}
</main>

<style>
  main { position: relative; height: 100vh; padding: 8px; overflow: hidden; }
  .bar { height: 36px; display: flex; align-items: flex-start; justify-content: flex-end; gap: 10px; font-size: 12px; font-weight: 560; }
  .bar span { padding: 4px 10px; border-radius: 999px; background: var(--card); border: 1px solid var(--line-2); }
  .bar button { position: relative; z-index: 2; height: 27px; padding: 0 14px; border-radius: 999px; border: 0; background: var(--accent); color: #fff; font-weight: 600; cursor: pointer; }
  .grid { display: grid; grid-template-columns: repeat(3, 150px); grid-auto-rows: 120px; gap: 12px; }
  section { padding: 14px 16px; border-radius: 20px; background: color-mix(in srgb, var(--panel) 88%, transparent); border: 1px solid var(--line-2); display: flex; flex-direction: column; justify-content: space-between; min-width: 0; }
  .unlocked section { border-color: var(--accent); }
  .name { font-size: 11px; font-weight: 650; letter-spacing: 0.06em; text-transform: uppercase; color: var(--text-3); }
  .value { font-size: 30px; font-weight: 660; letter-spacing: -0.02em; white-space: nowrap; }
  .value small { margin-left: 4px; font-size: 16px; font-weight: 600; color: var(--text-2); }
  .note { font-size: 12px; color: var(--text-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .drag { position: absolute; inset: 0; z-index: 1; cursor: grab; }
</style>
