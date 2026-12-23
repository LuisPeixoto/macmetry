<script lang="ts">
  import { getDisk } from "../../disk/api.ts";
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import Button from "../ui/Button.svelte";
  import Dialog from "./Dialog.svelte";

  const plan = $derived(store.plan);
  const done = $derived(store.outcomes.filter((o) => !o.error));
</script>

{#if store.dialog === "review" && plan}
  <Dialog title={t(plan.items.length === 1 ? "disk.review_title_one" : "disk.review_title", { n: plan.items.length, size: fmt.disk(plan.size) })} onclose={() => store.close()} width={560}>
    <p class="sub">{t("disk.review_text")}</p>
    <ul>
      {#each plan.items as item (item.path)}<li><span class="path">{item.path}</span><span class="num">{fmt.disk(item.size)}</span></li>{/each}
    </ul>
    {#if plan.refused.length}
      <h3 class="eyebrow">{t("disk.will_not")}</h3>
      <ul>
        {#each plan.refused as [path, why] (path)}<li><span class="path">{path}<span class="muted why">{t(`disk.refusal.${why}`)}</span></span></li>{/each}
      </ul>
    {/if}
    <div class="buttons">
      <Button kind="danger" disabled={!plan.items.length || store.busy} onclick={() => (store.dialog = "permanent")}>{t("disk.delete_forever_ask")}</Button>
      <span class="space"></span>
      <Button onclick={() => store.close()}>{t("disk.cancel")}</Button>
      <Button kind="primary" disabled={!plan.items.length || store.busy} onclick={() => store.execute("trash")}>{t("disk.to_trash")}</Button>
    </div>
  </Dialog>
{:else if store.dialog === "permanent" && plan}
  <Dialog title={t("disk.forever_title")} onclose={() => store.close()} danger width={440}>
    <p>{t(plan.items.length === 1 ? "disk.forever_text_one" : "disk.forever_text", { n: plan.items.length, size: fmt.disk(plan.size), files: fmt.num(plan.count) })}</p>
    <div class="buttons end">
      <Button onclick={() => (store.dialog = "review")}>{t("disk.back")}</Button>
      <Button kind="danger" disabled={store.busy} onclick={() => store.execute("permanent")}>{t("disk.delete_forever")}</Button>
    </div>
  </Dialog>
{:else if store.dialog === "result"}
  <Dialog title={t(store.mode === "trash" ? "disk.result_trash" : "disk.result_forever", { done: done.length, total: store.outcomes.length, size: fmt.disk(done.reduce((a, o) => a + o.size, 0)) })} onclose={() => store.close()}>
    <ul>
      {#each store.outcomes as o (o.path)}
        <li>
          <span class={o.error ? "bad" : "good"}>{o.error ? `✕ ${t("disk.result_failed")}` : `✓ ${t("disk.result_done")}`}</span>
          <span class="path">{o.path}{#if o.error}<span class="muted why">{o.refusal ? t(`disk.refusal.${o.refusal}`) : o.error}</span>{/if}</span>
        </li>
      {/each}
    </ul>
    {#if store.mode === "trash" && done.length}<p class="muted">{t("disk.result_note")}</p>{/if}
    <div class="buttons end">
      {#if store.mode === "trash" && done.length}<Button onclick={async () => (await getDisk()).openTrash()}>{t("disk.open_trash")}</Button>{/if}
      <Button kind="primary" onclick={() => store.close()}>{t("disk.finish")}</Button>
    </div>
  </Dialog>
{/if}

<style>
  p { margin: 0 0 10px; }
  h3 { margin: 12px 0 4px; }
  ul { list-style: none; margin: 0; padding: 0; max-height: 220px; overflow-y: auto; }
  li { display: flex; gap: 10px; padding: 6px 0; border-top: 1px solid var(--line); user-select: text; -webkit-user-select: text; }
  .path { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .why { display: block; font-size: 11.5px; }
  .good { color: var(--good); white-space: nowrap; }
  .bad { color: var(--bad); white-space: nowrap; }
  .buttons { display: flex; gap: 8px; margin-top: 16px; }
  .end { justify-content: flex-end; }
  .space { flex: 1; }
</style>
