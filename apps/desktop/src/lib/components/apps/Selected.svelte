<script lang="ts">
  // The chosen app: what it left, which of it goes along, and the confirmation. Only to the Trash.
  import { getBackend } from "../../api.ts";
  import { freed, suggested } from "../../apps.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { Plan } from "../../disk/types.ts";
  import type { InstalledApp, Leftover } from "../../types.ts";
  import Dialog from "../disk/Dialog.svelte";
  import Button from "../ui/Button.svelte";

  let { app, size, onremoved }: { app: InstalledApp; size: number | null | undefined; onremoved: (app: InstalledApp) => void } = $props();

  let leftovers = $state.raw<Leftover[] | null>(null);
  let chosen = $state.raw<string[]>([]);
  let plan = $state.raw<Plan | null>(null);
  let running = $state(false);
  let error = $state("");

  $effect(() => {
    const path = app.path;
    leftovers = null; chosen = []; plan = null; running = false; error = "";
    void getBackend().then((b) => b.appsLeftovers(path)).then((found) => {
      // The person may have chosen another app meanwhile.
      if (app.path !== path) return;
      leftovers = found;
      chosen = suggested(found);
    }).catch((e) => { if (app.path === path) { error = String(e); leftovers = []; } });
  });

  const toggle = (path: string) => (chosen = chosen.includes(path) ? chosen.filter((p) => p !== path) : [...chosen, path]);
  const total = $derived(freed(size, leftovers ?? [], chosen));
  const home = (path: string) => path.replace(/^\/Users\/[^/]+/, "~");

  async function prepare() {
    error = ""; running = false;
    try {
      const made = await (await getBackend()).appsPlan(app.path, chosen);
      running = made.running;
      plan = made.plan;
    } catch (e) { error = String(e); }
  }

  async function confirm() {
    const made = plan;
    plan = null;
    if (!made) return;
    const target = app;
    try {
      const outcomes = await (await getBackend()).appsExecute(made.token);
      const failed = outcomes.filter((o) => o.error);
      error = failed.map((o) => t("apps.failed", { path: home(o.path), why: o.refusal ? t(`disk.refusal.${o.refusal}`) : (o.error ?? "") })).join(" · ");
      if (!failed.some((o) => o.path === target.path)) onremoved(target);
    } catch (e) { error = String(e); }
  }
  const quit = async () => (await getBackend()).quitAsk(app.name);
</script>

<div class="row"><span>{t("apps.bundle")}</span><b class="num">{size === undefined ? "…" : size === null ? t("apps.unmeasured") : fmt.disk(size)}</b></div>
{#if leftovers === null}
  <p class="muted" role="status">{t("apps.looking")}</p>
{:else if !leftovers.length}
  <p class="muted">{t("apps.nothing_left")}</p>
{:else}
  {#each leftovers as l (l.path)}
    <label class="row">
      <span>
        <input type="checkbox" checked={chosen.includes(l.path)} disabled={!l.removable || !!app.keep} onchange={() => toggle(l.path)} />
        {t(`apps.kind.${l.kind}`)}
        {#if !l.removable}<em>{t("apps.admin")}</em>{:else if l.shared}<em>{t("apps.shared")}</em>{/if}
        <small title={l.path}>{home(l.path)}</small>
      </span>
      <b class="num">{l.size === null ? "–" : fmt.disk(l.size)}</b>
    </label>
  {/each}
{/if}

{#if app.keep}
  <p class="muted">{t(`apps.keep.${app.keep}`)}</p>
{:else}
  <div class="act">
    <Button kind="danger" disabled={leftovers === null} onclick={prepare}>{t("apps.trash")}</Button>
    {#if total !== null}<span class="muted num">{fmt.disk(total)}</span>{/if}
  </div>
  <p class="muted note">{t("apps.trash_note")}</p>
{/if}
{#if running}
  <p class="warn" role="status">{t("apps.running", { name: app.name })} <Button onclick={quit}>{t("apps.quit", { name: app.name })}</Button></p>
{/if}
{#if error}<p class="msg" role="alert">{error}</p>{/if}

{#if plan}
  <Dialog title={t("apps.confirm_title", { name: app.name })} onclose={() => (plan = null)}>
    <p>{t("apps.confirm_text")}</p>
    <ul>{#each plan.items as item (item.path)}<li><span>{home(item.path)}</span> <span class="muted num">{fmt.disk(item.size)}</span></li>{/each}</ul>
    {#each plan.refused as [path, why] (path)}
      <p class="muted">{t("apps.failed", { path: home(path), why: t(`disk.refusal.${why}`) })}</p>
    {/each}
    <p class="muted">{t("apps.confirm_total", { size: fmt.disk(plan.size), n: fmt.num(plan.items.length) })}</p>
    <div class="buttons">
      <Button onclick={() => (plan = null)}>{t("apps.cancel")}</Button>
      {#if plan.items.length}<Button kind="primary" onclick={confirm}>{t("apps.confirm")}</Button>{/if}
    </div>
  </Dialog>
{/if}

<style>
  .row { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; padding: 7px 0; border-top: 1px solid var(--line); }
  .row > span { min-width: 0; }
  label.row { cursor: pointer; }
  input { accent-color: var(--accent); margin-right: 6px; }
  em { font-style: normal; font-size: 11px; color: var(--warn); margin-left: 6px; }
  small { display: block; color: var(--text-3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  b { white-space: nowrap; }
  .act { display: flex; align-items: center; gap: 12px; margin-top: 12px; }
  .note { font-size: 11.5px; margin: 8px 0 0; }
  .warn { color: var(--warn); }
  .msg { color: var(--bad); }
  ul { max-height: 220px; overflow: auto; padding-left: 18px; }
  li { overflow-wrap: anywhere; }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 14px; }
</style>
