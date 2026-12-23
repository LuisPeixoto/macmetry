<script lang="ts">
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import Button from "../ui/Button.svelte";

  const size = $derived(store.marked.reduce((a, m) => a + m.size, 0));
</script>

{#if store.marked.length}
  <div class="basket">
    <b class="num">{t(store.marked.length === 1 ? "disk.marked_one" : "disk.marked", { n: store.marked.length, size: fmt.disk(size) })}</b>
    <span class="muted names">{store.marked.map((m) => m.name).join(", ")}</span>
    <Button onclick={() => (store.marked = [])}>{t("disk.clear_marked")}</Button>
    <Button kind="primary" disabled={store.busy} onclick={() => store.review()}>{t("disk.review")}</Button>
  </div>
{/if}

<style>
  .basket { display: flex; align-items: center; gap: 12px; padding: 10px 28px; border-top: 1px solid var(--line-2); background: var(--card); flex: none; }
  .names { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
