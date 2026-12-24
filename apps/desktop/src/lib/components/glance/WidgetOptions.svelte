<script lang="ts">
  import { onMount } from "svelte";
  import { live } from "../../stores/live.svelte.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { getBackend } from "../../api.ts";
  import type { Settings } from "../../types.ts";
  import Button from "../ui/Button.svelte";
  import Chip from "../ui/Chip.svelte";
  import SettingRow from "../ui/SettingRow.svelte";
  import Toggle from "../ui/Toggle.svelte";

  let { onchange }: { onchange: (patch: Partial<Settings>) => void } = $props();

  const s = $derived(settings.value);
  // The battery card is offered only where there is one.
  const cards = $derived(
    ["cpu", "memory", "battery", "disk", "temp", "network"].filter((c) => c !== "battery" || live.info?.capabilities.battery),
  );
  const toggle = (card: string) =>
    onchange({ widgets: s.widgets.includes(card) ? s.widgets.filter((c) => c !== card) : [...s.widgets, card] });

  let unlocked = $state(false);
  onMount(() => {
    let stop = () => {};
    void (async () => {
      const backend = await getBackend();
      unlocked = await backend.widgetsUnlocked();
      stop = await backend.onWidgetsUnlocked((v) => (unlocked = v));
    })();
    return () => stop();
  });
  const move = async () => (await getBackend()).widgetsMove(!unlocked);
</script>

<SettingRow label={t("widgets.show")} description={t("widgets.show_text")}>
  <Toggle label={t("widgets.show")} checked={s.widgets_enabled} onchange={(v) => onchange({ widgets_enabled: v })} />
</SettingRow>
<SettingRow label={t("widgets.cards")}>
  {#each cards as card (card)}
    <Chip label={t(`widgets.card.${card}`)} on={s.widgets.includes(card)} disabled={!s.widgets_enabled} onclick={() => toggle(card)} />
  {/each}
</SettingRow>
<SettingRow label={t("widgets.move")} description={t("widgets.move_text")}>
  <Button disabled={!s.widgets_enabled || !s.widgets.length} onclick={move}>{unlocked ? t("widgets.lock") : t("widgets.unlock")}</Button>
</SettingRow>
