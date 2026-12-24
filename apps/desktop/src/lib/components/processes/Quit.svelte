<script lang="ts">
  // Quitting what is selected: ask first, and only offer to force what did not leave.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import type { QuitPlan } from "../../types.ts";
  import Dialog from "../disk/Dialog.svelte";
  import Button from "../ui/Button.svelte";

  let { pids, name, app, auto = false, onanswer }: {
    pids: number[]; name: string; app: boolean;
    /** Open the question at once, for a request made elsewhere. */
    auto?: boolean;
    /** The question was closed, with a yes or a no. */
    onanswer?: (confirmed: boolean) => void;
  } = $props();

  /** How long an app has to leave before forcing is offered. */
  const PATIENCE_MS = 5000;

  let plan = $state.raw<QuitPlan | null>(null);
  let asked = $state.raw<number[]>([]);
  let waited = $state(false);
  let error = $state("");

  const alive = $derived(asked.filter((pid) => live.processes.some((p) => p.pid === pid)));

  async function prepare(force: boolean) {
    error = "";
    try { plan = await (await getBackend()).quitPlan(force ? alive : pids, force); }
    catch (e) { error = String(e); }
  }

  onMount(() => { if (auto) void prepare(false); });

  function cancel() {
    plan = null;
    onanswer?.(false);
  }

  async function confirm() {
    const chosen = plan;
    plan = null;
    if (!chosen) return;
    onanswer?.(true);
    try {
      const sent = await (await getBackend()).quitExecute(chosen.token);
      error = sent.filter((s) => s.error).map((s) => `${s.name}: ${s.error}`).join(" · ");
      asked = sent.map((s) => s.pid);
      waited = false;
      setTimeout(() => (waited = true), PATIENCE_MS);
    } catch (e) { error = String(e); }
  }

  const reasons = $derived([...new Set(plan?.refused.map((r) => r.reason) ?? [])]);
</script>

<div class="quit">
  {#if asked.length && alive.length && waited}
    <span class="muted">{t("quit.still_open")}</span>
    <Button kind="danger" onclick={() => prepare(true)}>{t("quit.force")}</Button>
  {:else if asked.length && alive.length}
    <span class="muted" role="status">{t("quit.waiting")}</span>
  {:else}
    <Button onclick={() => prepare(false)}>{t(app ? "quit.app" : "quit.process")}</Button>
    <span class="muted">{t("quit.note")}</span>
  {/if}
  {#if error}<span class="error" role="alert">{error}</span>{/if}
</div>

{#if plan}
  <Dialog title={t(plan.force ? "quit.force_title" : "quit.title", { name })} danger={plan.force} onclose={cancel}>
    {#if plan.targets.length}
      <p>{t(plan.force ? "quit.force_text" : "quit.text")}</p>
      <ul>{#each plan.targets as target (target.pid)}<li>{target.name} <span class="muted">PID {target.pid}</span></li>{/each}</ul>
    {/if}
    {#each reasons as reason (reason)}
      <p class="muted">{t(`quit.refused.${reason}`, { n: plan.refused.filter((r) => r.reason === reason).length })}</p>
    {/each}
    <div class="buttons">
      <Button onclick={cancel}>{t("quit.cancel")}</Button>
      {#if plan.targets.length}
        <Button kind={plan.force ? "danger" : "primary"} onclick={confirm}>{t(plan.force ? "quit.force_confirm" : "quit.confirm")}</Button>
      {/if}
    </div>
  </Dialog>
{/if}

<style>
  .quit { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; font-size: 12px; }
  .error { color: var(--bad); }
  ul { max-height: 180px; overflow: auto; padding-left: 18px; }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 14px; }
</style>
