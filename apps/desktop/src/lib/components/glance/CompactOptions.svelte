<script lang="ts">
  import { settings } from "../../stores/settings.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { getBackend } from "../../api.ts";
  import type { Settings } from "../../types.ts";
  import Button from "../ui/Button.svelte";
  import SettingRow from "../ui/SettingRow.svelte";
  import Toggle from "../ui/Toggle.svelte";

  let { onchange }: { onchange: (patch: Partial<Settings>) => void } = $props();
  const open = async () => (await getBackend()).compactOpen();
</script>

<SettingRow label={t("compact.open")}>
  <Button onclick={open}>{t("compact.open")}</Button>
</SettingRow>
<SettingRow label={t("compact.on_top")}>
  <Toggle label={t("compact.on_top")} checked={settings.value.compact_on_top} onchange={(v) => onchange({ compact_on_top: v })} />
</SettingRow>
