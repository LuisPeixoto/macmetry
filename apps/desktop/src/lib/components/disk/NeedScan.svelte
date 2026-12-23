<script lang="ts">
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import Button from "../ui/Button.svelte";
</script>

<div class="card center" role="status">
  {#if store.status?.running}
    <div class="mid">{t("disk.scanning_items", { n: fmt.num(store.status.items) })}</div>
    <p class="sub">{t("disk.scanning_note_lists")}</p>
    <Button onclick={() => store.cancel()}>{t("disk.cancel")}</Button>
  {:else}
    <div class="mid">{t("disk.scan_title")}</div>
    <p class="sub">{t("disk.scan_text")}</p>
    <Button kind="primary" onclick={() => store.scan(store.status?.root || "/")}>{t("disk.scan")}</Button>
  {/if}
</div>

<style>
  .center { margin: 0 28px 16px; flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; text-align: center; }
  p { max-width: 440px; margin: 0; }
</style>
