<script lang="ts">
  import { onMount } from "svelte";
  import { live } from "../../stores/live.svelte.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { getBackend } from "../../api.ts";
  import { getDisk } from "../../disk/api.ts";
  import type { HistoryStats, Settings } from "../../types.ts";
  import Card from "../ui/Card.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Select from "../ui/Select.svelte";
  import Chip from "../ui/Chip.svelte";
  import Button from "../ui/Button.svelte";
  import Icon from "../ui/Icon.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import SettingRow from "../ui/SettingRow.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";

  const s = $derived(settings.value);
  let stats = $state.raw<HistoryStats | null>(null);
  let error = $state("");
  let confirming = $state(false);

  async function set(patch: Partial<Settings>) {
    try { await settings.update(patch); error = ""; }
    catch (e) { error = String(e); }
  }
  async function refreshStats() {
    try { stats = await (await getBackend()).historyStats(); } catch { stats = null; }
  }
  onMount(refreshStats);

  let appsForgotten = $state(false);
  async function forgetApps() {
    try { await (await getBackend()).clearApps(); appsForgotten = true; await refreshStats(); }
    catch (e) { error = String(e); }
  }

  let forgotten = $state(false);
  async function forget() {
    try { await (await getDisk()).historyClear(); forgotten = true; }
    catch (e) { error = String(e); }
  }

  async function wipe() {
    if (!confirming) { confirming = true; return; }
    try { await (await getBackend()).clearHistory(); confirming = false; await refreshStats(); }
    catch (e) { error = String(e); confirming = false; }
  }

  const CURRENCIES = ["BRL", "USD", "EUR", "GBP", "JPY", "CNY", "CAD", "AUD", "CHF", "MXN", "ARS", "INR"];
  // An empty field means no price, so no cost is shown.
  const setPrice = (text: string) => set({ kwh_price: text.trim() === "" ? null : Number(text) });

  // The battery is offered only where there is one.
  const menuItems = $derived(
    ["cpu", "memory", "temp", "power", "network", "gpu", "battery"].filter((i) => i !== "battery" || live.info?.capabilities.battery),
  );
  const CHART_ITEMS = ["cpu", "memory", "gpu", "network"];
  const charted = $derived(s.menu_bar_items.filter((i) => CHART_ITEMS.includes(i)));
  const toggleChart = (item: string) =>
    set({ menu_bar_charts: s.menu_bar_charts.includes(item) ? s.menu_bar_charts.filter((i) => i !== item) : [...s.menu_bar_charts, item] });
  const toggleItem = (item: string) => {
    const has = s.menu_bar_items.includes(item);
    if (!has && s.menu_bar_items.length >= 6) return;
    set({ menu_bar_items: has ? s.menu_bar_items.filter((i) => i !== item) : [...s.menu_bar_items, item] });
  };
</script>

<ViewHeader title={t("nav.settings")} subtitle={t("settings.subtitle")} />

<div class="scroll">
  <div class="stack">
    {#if error}<p class="msg">{error}</p>{/if}

    <Card title={t("settings.appearance")} icon="settings">
      <SettingRow label={t("settings.language")} description={t("settings.language_text")}>
        <Select label={t("settings.language")} value={s.language} onchange={(v) => set({ language: v })}
          options={[{ value: "system", label: t("settings.system") }, { value: "en", label: "English" }, { value: "pt-BR", label: "Português (Brasil)" }]} />
      </SettingRow>
      <SettingRow label={t("settings.theme")}>
        <Segmented label={t("settings.theme")} value={s.theme} onchange={(v) => set({ theme: v })}
          options={[{ value: "system", label: t("settings.system") }, { value: "dark", label: t("settings.dark") }, { value: "light", label: t("settings.light") }]} />
      </SettingRow>
    </Card>

    <Card title={t("settings.sampling")} icon="history">
      <SettingRow label={t("settings.interval")} description={t("settings.interval_text")}>
        <Segmented label={t("settings.interval")} value={String(s.interval_ms)} onchange={(v) => set({ interval_ms: Number(v) })}
          options={[500, 1000, 2000, 5000].map((ms) => ({ value: String(ms), label: `${ms / 1000} s` }))} />
      </SettingRow>
      <SettingRow label={t("settings.record")} description={t("settings.record_text")}>
        <Toggle label={t("settings.record")} checked={s.record_history} onchange={(v) => set({ record_history: v })} />
      </SettingRow>
      <SettingRow label={t("settings.record_apps")} description={t("settings.record_apps_text")}>
        <Button disabled={appsForgotten} onclick={forgetApps}>{appsForgotten ? t("settings.forgotten") : t("settings.forget_apps")}</Button>
        <Toggle label={t("settings.record_apps")} checked={s.record_apps} disabled={!s.record_history} onchange={(v) => set({ record_apps: v })} />
      </SettingRow>
    </Card>

    <Card title={t("nav.network")} icon="network">
      <SettingRow label={t("settings.probe")} description={t("settings.probe_text")}>
        <Toggle label={t("settings.probe")} checked={s.network_probe} onchange={(v) => set({ network_probe: v })} />
      </SettingRow>
    </Card>

    <Card title={t("settings.disk")} icon="disk">
      <SettingRow label={t("settings.remember")} description={t("settings.remember_text")}>
        <Button disabled={forgotten} onclick={forget}>{forgotten ? t("settings.forgotten") : t("settings.forget")}</Button>
        <Toggle label={t("settings.remember")} checked={s.remember_scans} onchange={(v) => set({ remember_scans: v })} />
      </SettingRow>
    </Card>

    <Card title={t("settings.energy")} icon="battery">
      <SettingRow label={t("settings.price")} description={t("settings.price_text")}>
        <input class="price num" type="number" min="0" step="0.01" inputmode="decimal" aria-label={t("settings.price")}
          value={s.kwh_price ?? ""} onchange={(e) => setPrice(e.currentTarget.value)} />
        <Select label={t("settings.currency")} value={s.currency} onchange={(v) => set({ currency: v })}
          options={[{ value: "", label: t("settings.no_currency") }, ...CURRENCIES.map((c) => ({ value: c, label: c }))]} />
      </SettingRow>
    </Card>

    <Card title={t("settings.menu_bar")} icon="overview">
      <SettingRow label={t("settings.menu_bar_show")} description={t("settings.menu_bar_text")}>
        <Toggle label={t("settings.menu_bar_show")} checked={s.menu_bar_enabled} onchange={(v) => set(v ? { menu_bar_enabled: true } : { menu_bar_enabled: false, hide_dock_icon: false })} />
      </SettingRow>
      <SettingRow label={t("settings.menu_bar_items")} description={t("settings.menu_bar_items_text")}>
        {#each menuItems as item (item)}
          <Chip label={t(`settings.item.${item}`)} on={s.menu_bar_items.includes(item)} disabled={!s.menu_bar_enabled || (!s.menu_bar_items.includes(item) && s.menu_bar_items.length >= 6)} onclick={() => toggleItem(item)} />
        {/each}
      </SettingRow>
      {#if charted.length}
        <SettingRow label={t("settings.menu_bar_charts")} description={t("settings.menu_bar_charts_text")}>
          {#each charted as item (item)}
            <Chip label={t(`settings.item.${item}`)} on={s.menu_bar_charts.includes(item)} disabled={!s.menu_bar_enabled} onclick={() => toggleChart(item)} />
          {/each}
        </SettingRow>
      {/if}
      <SettingRow label={t("settings.keep_running")} description={t("settings.keep_running_text")}>
        <Toggle label={t("settings.keep_running")} checked={s.keep_running} onchange={(v) => set({ keep_running: v })} />
      </SettingRow>
      <SettingRow label={t("settings.hide_dock")} description={t("settings.hide_dock_text")}>
        <Toggle label={t("settings.hide_dock")} checked={s.hide_dock_icon} disabled={!s.menu_bar_enabled} onchange={(v) => set({ hide_dock_icon: v })} />
      </SettingRow>
    </Card>

    <Card title={t("settings.data")} icon="disk">
      <SettingRow label={t("settings.folder")} description={t("settings.folder_text")}>
        <code>{live.info?.data_dir ?? ""}</code>
      </SettingRow>
      <SettingRow label={t("settings.history_size")} description={stats ? t("settings.history_rows", { n: fmt.num(stats.raw_rows + stats.minute_rows) }) : undefined}>
        <b class="num">{stats ? fmt.disk(stats.file_bytes) : "–"}</b>
      </SettingRow>
      <SettingRow label={t("settings.delete_history")} description={t("settings.delete_history_text")}>
        <Button kind="danger" onclick={wipe}><Icon name="trash" size={14} />{confirming ? t("settings.confirm_delete") : t("settings.delete")}</Button>
        {#if confirming}<Button onclick={() => (confirming = false)}>{t("alerts.cancel")}</Button>{/if}
      </SettingRow>
    </Card>

    <Card title={t("settings.about")} icon="info">
      <SettingRow label="macmetry" description={t("settings.about_text")}>
        <span class="muted num">v{live.info?.version ?? ""}</span>
      </SettingRow>
      <SettingRow label={t("settings.privacy")} description={t("settings.privacy_text")}><span></span></SettingRow>
    </Card>
  </div>
</div>

<style>
  .msg { margin: 0; padding: 10px 14px; border-radius: 10px; background: var(--card); border: 1px solid color-mix(in srgb, var(--bad) 40%, transparent); color: var(--bad); font-size: 12.5px; user-select: text; -webkit-user-select: text; }
  .price { width: 96px; font: inherit; color: var(--text); background: var(--card-2); border: 1px solid var(--line); border-radius: 7px; padding: 5px 8px; text-align: right; }
  code { font: 12px var(--mono); background: var(--card-2); border: 1px solid var(--line); padding: 4px 8px; border-radius: 7px; user-select: text; -webkit-user-select: text; max-width: 340px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
