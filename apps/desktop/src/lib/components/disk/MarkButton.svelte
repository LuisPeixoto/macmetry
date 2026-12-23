<script lang="ts">
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import Button from "../ui/Button.svelte";

  let { path, size, disabled = false }: { path: string; size: number; disabled?: boolean } = $props();
  const name = $derived(path.slice(path.lastIndexOf("/") + 1));
  const marked = $derived(store.isMarked(path));
</script>

<Button disabled={disabled && !marked} title={marked ? t("disk.remove_mark", { name }) : t("disk.add", { name })} onclick={() => store.toggle({ path, size, name })}>
  {marked ? t("disk.marked_yes") : t("disk.mark")}
</Button>
