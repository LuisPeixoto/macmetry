<script lang="ts">
  // Handing the readings to monitoring systems. Each is off until turned on here.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import type { ExportersStatus, Settings } from "../../types.ts";
  import Button from "../ui/Button.svelte";
  import Card from "../ui/Card.svelte";
  import Select from "../ui/Select.svelte";
  import SettingRow from "../ui/SettingRow.svelte";
  import Toggle from "../ui/Toggle.svelte";

  /** The paired Macs, or `null` while My Macs is off and there is nothing to export of them. */
  let { peers }: { peers: { key: string; name: string }[] | null } = $props();

  const s = $derived(settings.value);
  let status = $state.raw<ExportersStatus | null>(null);
  let header = $state("");
  let address = $state("");
  let which = $state("");
  let saved = $state("");
  let error = $state("");

  async function read() {
    try { status = await (await getBackend()).exportersStatus(); } catch (e) { error = String(e); }
  }
  onMount(() => {
    address = settings.value.otlp_endpoint;
    void read();
    const timer = setInterval(read, 3_000);
    return () => clearInterval(timer);
  });

  async function set(patch: Partial<Settings>) {
    try { await settings.update(patch); error = ""; } catch (e) { error = String(e); }
    await read();
  }
  async function keepHeader(value: string | null) {
    try { await (await getBackend()).exportersSetHeader(value, address); header = ""; error = ""; } catch (e) { error = String(e); }
    await read();
  }
  async function save(format: "csv" | "json") {
    try {
      const path = await (await getBackend()).fleetExport(format, which || null);
      saved = path ? t("export.saved", { path }) : "";
      error = "";
    } catch (e) { error = String(e); }
  }
  const copy = (text: string) => void navigator.clipboard?.writeText(text);
</script>

<Card title={t("export.title")} icon="upload">
  <SettingRow label={t("export.prometheus")} description={status?.port ? t("export.serving", { port: status.port }) : t("export.prometheus_text")}>
    <Toggle label={t("export.prometheus")} checked={s.prometheus_enabled} onchange={(v) => set({ prometheus_enabled: v })} />
  </SettingRow>
  {#if s.prometheus_enabled}
    <SettingRow label={t("export.network")} description={t("export.network_text")}>
      <Toggle label={t("export.network")} checked={s.prometheus_network} onchange={(v) => set({ prometheus_network: v })} />
    </SettingRow>
    {#if status?.token}
      <SettingRow label={t("export.token")}>
        <code>{status.token}</code>
        <Button onclick={() => copy(status!.token!)}>{t("export.copy")}</Button>
      </SettingRow>
    {/if}
    {#if status?.page_error}<p class="msg" role="alert">{status.page_error}</p>{/if}
  {/if}

  <SettingRow label={t("export.otlp")} description={t("export.otlp_text")}>
    <input type="url" aria-label={t("export.address")} placeholder="https://" bind:value={address} spellcheck="false" autocomplete="off" onchange={() => s.otlp_enabled && set({ otlp_endpoint: address })} />
    <Toggle label={t("export.otlp")} checked={s.otlp_enabled} disabled={!address.trim()} onchange={(v) => set({ otlp_enabled: v, otlp_endpoint: address })} />
  </SettingRow>
  <SettingRow label={t("export.header")} description={status?.header_set ? t("export.header_set") : undefined}>
    <input type="password" aria-label={t("export.header")} placeholder={t("export.header_hint")} bind:value={header} autocomplete="off" />
    <Button disabled={!header.trim() || !address.trim()} onclick={() => keepHeader(header)}>{t("export.save")}</Button>
    {#if status?.header_set}<Button onclick={() => keepHeader(null)}>{t("export.forget")}</Button>{/if}
  </SettingRow>
  {#if s.otlp_enabled && status?.send_error}
    <p class="msg" role="alert">{status.send_error}</p>
  {:else if s.otlp_enabled && status?.sent_ms}
    <p class="muted" role="status">{t("export.sent", { time: fmt.clock(status.sent_ms, true) })}</p>
  {/if}

  {#if peers}
    <SettingRow label={t("export.files")} description={t("export.files_text")}>
      <Select label={t("export.files")} value={which} onchange={(v) => (which = v)}
        options={[{ value: "", label: t("export.all") }, ...peers.map((p) => ({ value: p.key, label: p.name }))]} />
      <Button onclick={() => save("csv")}>CSV</Button>
      <Button onclick={() => save("json")}>JSON</Button>
    </SettingRow>
    {#if saved}<p class="muted" role="status">{saved}</p>{/if}
  {/if}
  {#if error}<p class="msg" role="alert">{error}</p>{/if}
</Card>

<style>
  input { width: 250px; max-width: 40vw; height: 30px; border-radius: 9px; border: 1px solid var(--line-2); background: var(--card-2); color: var(--text); font: inherit; padding: 0 10px; }
  code { font: 11.5px var(--mono); max-width: 34ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; user-select: text; -webkit-user-select: text; }
  .msg { color: var(--bad); margin: 8px 0 0; }
</style>
