<script lang="ts">
  import { onMount } from "svelte";
  import { getDisk } from "../../disk/api.ts";
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { DuplicateStatus } from "../../disk/types.ts";
  import Button from "../ui/Button.svelte";
  import FilePath from "./FilePath.svelte";
  import MarkButton from "./MarkButton.svelte";

  let status = $state.raw<DuplicateStatus | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let alive = true;

  async function refresh() {
    clearTimeout(timer);
    try {
      const next = await (await getDisk()).duplicatesStatus();
      if (!alive) return;
      status = next;
      if (next.running) timer = setTimeout(refresh, 500);
    } catch (e) { store.error = String(e); }
  }

  async function start() {
    try { await (await getDisk()).duplicatesStart(); await refresh(); }
    catch (e) { store.error = String(e); }
  }

  async function cancel() {
    await (await getDisk()).duplicatesCancel();
    await refresh();
  }

  onMount(() => {
    alive = true;
    return () => { alive = false; clearTimeout(timer); };
  });
  // Again after a removal or a new scan, which change what is left.
  $effect(() => { void store.status?.result; void refresh(); });

  const groups = $derived(status?.groups ?? null);
  /** What removing every extra copy would free; copies that share their space free nothing. */
  const reclaimable = $derived((groups ?? []).reduce((sum, g) => sum + g.size * Math.max(0, g.copies.filter((c) => !c.cloned).length - (g.copies.some((c) => c.cloned) ? 0 : 1)), 0));
</script>

{#if status?.running}
  <div class="card center" role="status">
    <div class="mid">{t("disk.dup.comparing", { size: fmt.disk(status.read) })}</div>
    <Button onclick={cancel}>{t("disk.cancel")}</Button>
  </div>
{:else if groups}
  <div class="muted">{t(groups.length ? "disk.dup.summary" : "disk.dup.none", { n: groups.length, size: fmt.disk(reclaimable) })}</div>
  {#each groups.slice(0, 200) as g (g.copies[0].path)}
    {@const kept = g.copies.filter((c) => !store.isMarked(c.path)).length}
    <div class="card">
      <header><b>{g.copies[0].path.slice(g.copies[0].path.lastIndexOf("/") + 1)}</b><span class="muted">{t("disk.dup.group", { n: g.copies.length, size: fmt.disk(g.size) })}</span></header>
      {#each g.copies as c (c.path)}
        <div class="copy">
          <div class="where"><FilePath path={c.path} note={c.cloned ? t("disk.note.cloned") : ""} /></div>
          {#if !store.isMarked(c.path) && kept === 1}<span class="pill">{t("disk.dup.kept")}</span>{/if}
          <MarkButton path={c.path} size={g.size} disabled={kept === 1} />
        </div>
      {/each}
    </div>
  {/each}
  {#if groups.length}<div class="muted">{t("disk.dup.always_one")}</div>{/if}
{:else}
  <div class="card center">
    <p class="sub">{t("disk.dup.explain")}</p>
    <Button kind="primary" onclick={start}>{t("disk.dup.start")}</Button>
  </div>
{/if}

<style>
  .center { display: flex; flex-direction: column; align-items: center; gap: 12px; text-align: center; padding: 36px 24px; }
  p { max-width: 460px; margin: 0; }
  header { display: flex; justify-content: space-between; gap: 12px; margin-bottom: 4px; }
  .copy { display: flex; align-items: center; gap: 10px; padding: 7px 0; border-top: 1px solid var(--line); }
  .where { flex: 1; min-width: 0; }
</style>
