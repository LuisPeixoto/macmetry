<script lang="ts">
  // A question asked from outside this window, such as by the menu bar popover or a script: quit this app? It opens
  // the same confirmation as the lists do, and nothing quits without the click in it.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { watchAllProcesses } from "../../stores/processes.ts";
  import { heaviestApp } from "../../processes.ts";
  import Button from "../ui/Button.svelte";
  import Quit from "./Quit.svelte";

  /** A list of every process takes a reading or two to arrive. */
  const SETTLE_MS = 2500;

  let name = $state<string | null>(null);
  let ready = $state(false);
  let stopWatching = () => {};
  let settle: ReturnType<typeof setTimeout> | undefined;

  let waitingFor = $state(false);
  const processes = $derived(live.processes.filter((p) => (p.app ?? p.name) === name));

  /** A question is open and not yet answered. */
  let pending = false;

  function close() {
    pending = false;
    waitingFor = false;
    name = null;
    ready = false;
    clearTimeout(settle);
    stopWatching();
    stopWatching = () => {};
    void getBackend().then((b) => b.quitAnswered());
  }

  async function take() {
    const asked = await (await getBackend()).quitAsked();
    if (!asked || pending) return;
    pending = true;
    waitingFor = true;
    name = asked.app;
    pids = [];
    ready = false;
    stopWatching();
    stopWatching = watchAllProcesses();
    settle = setTimeout(() => {
      // With no name given, the heaviest is picked once every process has been read.
      name ??= heaviestApp(live.processes);
      ready = true;
      if (name === null) close();
    }, SETTLE_MS);
  }

  onMount(() => {
    let stop = () => {};
    void (async () => {
      stop = await (await getBackend()).onQuitAsked(take);
      await take();
    })();
    return () => { stop(); clearTimeout(settle); stopWatching(); };
  });

  // Only the request is over once it is answered; what was asked to quit is still followed here.
  let pids = $state.raw<number[]>([]);
  $effect(() => { if (ready && !pids.length) pids = processes.map((p) => p.pid); });
  const answered = (confirmed: boolean) => {
    if (!confirmed) { close(); pids = []; }
    else {
      pending = false;
      void getBackend().then((b) => b.quitAnswered());
    }
  };
</script>

{#if waitingFor}
  <aside class="card" aria-label={name ? t("quit.asked", { name }) : t("quit.preparing")}>
    {#if name}<b>{t("quit.asked", { name })}</b>{/if}
    {#if !ready || !name}
      <span class="muted" role="status">{t("quit.preparing")}</span>
    {:else if pids.length}
      <Quit {pids} {name} app={processes.some((p) => p.app === name)} auto onanswer={answered} />
    {:else}
      <span class="muted">{t("quit.not_running", { name })}</span>
    {/if}
    <Button onclick={() => { close(); pids = []; }}>{t("quit.dismiss")}</Button>
  </aside>
{/if}

<style>
  aside { position: fixed; right: 20px; bottom: 20px; z-index: 20; max-width: 460px; display: flex; flex-direction: column; align-items: flex-start; gap: 8px; padding: 14px 16px; box-shadow: var(--shadow); }
</style>
