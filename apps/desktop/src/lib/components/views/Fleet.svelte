<script lang="ts">
  // The paired Macs side by side, over the local network. Off until the person turns it on.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { C } from "../../colors.ts";
  import { macStatus } from "../../fleet.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import type { FleetReport, FleetStatus } from "../../types.ts";
  import Dialog from "../disk/Dialog.svelte";
  import Exporters from "../fleet/Exporters.svelte";
  import Pairing from "../fleet/Pairing.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";
  import Button from "../ui/Button.svelte";
  import Card from "../ui/Card.svelte";
  import SettingRow from "../ui/SettingRow.svelte";
  import Toggle from "../ui/Toggle.svelte";

  let status = $state.raw<FleetStatus | null>(null);
  let now = $state(Date.now());
  let pairing = $state(false);
  let leaving = $state.raw<{ key: string; name: string } | null>(null);
  let error = $state("");

  async function read() {
    try { status = await (await getBackend()).fleetStatus(); now = Date.now(); } catch (e) { error = String(e); }
  }
  onMount(() => {
    void read();
    const timer = setInterval(read, 1_500);
    return () => clearInterval(timer);
  });

  async function set(patch: { fleet_enabled?: boolean; fleet_name?: string }) {
    try { await settings.update(patch); error = ""; } catch (e) { error = String(e); }
    await read();
  }
  async function unpair() {
    const mac = leaving;
    leaving = null;
    if (!mac) return;
    try { await (await getBackend()).fleetUnpair(mac.key); } catch (e) { error = String(e); }
    await read();
  }

  interface Mac { id: string; name: string; report: FleetReport | null; seen: number | null | undefined; key: string | null }
  const macs = $derived<Mac[]>(
    status?.this
      ? [
          { id: "this", name: status.this.name, report: status.this, seen: undefined, key: null },
          ...status.peers.map((p) => ({ id: p.key, name: p.name, report: p.report, seen: p.seen_ms, key: p.key })),
        ]
      : [],
  );
  const bars = [
    { id: "cpu", color: C.cpu, value: (r: FleetReport) => r.cpu_pct },
    { id: "memory", color: C.memory, value: (r: FleetReport) => r.memory_pct },
    { id: "disk", color: "var(--accent)", value: (r: FleetReport) => r.disk_used_pct },
  ];
  const note = (mac: Mac) =>
    mac.seen === undefined ? t("fleet.this") : mac.seen === null ? t("fleet.never") : macStatus(mac.report, mac.seen, now) === "away" ? t("fleet.seen", { time: fmt.duration((now - mac.seen) / 1000) }) : "";
  const tone = { good: "good", attention: "warn", disk_full: "bad", away: "" } as const;
</script>

<ViewHeader title={t("nav.fleet")} subtitle={t("fleet.subtitle")} />

<div class="scroll">
  <div class="stack">
    {#if error || status?.error}<p class="msg" role="alert">{error || status?.error}</p>{/if}

    <Card>
      <SettingRow label={t("fleet.turn_on")} description={t("fleet.turn_on_text")}>
        <Toggle label={t("fleet.turn_on")} checked={settings.value.fleet_enabled || !!status?.enabled} onchange={(v) => set({ fleet_enabled: v })} />
      </SettingRow>
      <SettingRow label={t("fleet.name")} description={t("fleet.name_text")}>
        <input type="text" maxlength="64" aria-label={t("fleet.name")} value={settings.value.fleet_name} onchange={(e) => set({ fleet_name: e.currentTarget.value })} />
      </SettingRow>
    </Card>

    {#if status?.enabled}
      <div class="macs">
        {#each macs as mac (mac.id)}
          {@const state = macStatus(mac.report, mac.seen, now)}
          <Card>
            <div class="head"><b>{mac.name}</b><span class="pill {tone[state]}"><span aria-hidden="true">●</span> {t(`fleet.status.${state}`)}</span></div>
            <div class="muted sub">{[mac.report?.chip, note(mac)].filter(Boolean).join(" · ")}</div>
            {#if mac.report}
              {#each bars as bar (bar.id)}
                {@const v = bar.value(mac.report)}
                {#if v !== null}
                  <div class="bar"><span>{t(`fleet.${bar.id}`)}</span><span class="track" aria-hidden="true"><i style="width:{v}%;background:{bar.color}"></i></span><b class="num">{fmt.percent(v)}</b></div>
                {/if}
              {/each}
            {/if}
            {#if mac.key}<div class="end"><Button onclick={() => (leaving = { key: mac.key!, name: mac.name })}>{t("fleet.unpair")}</Button></div>{/if}
          </Card>
        {/each}
      </div>

      {#if status.peers.length}
        <Card title={t("fleet.compare")} icon="table" pad={false}>
          <div class="tablewrap">
            <table class="table">
              <thead><tr><th>{t("fleet.mac")}</th><th class="r">{t("fleet.temperature")}</th><th class="r">{t("fleet.energy")}</th><th>{t("fleet.drive")}</th><th class="r">{t("fleet.alerts")}</th><th class="r">{t("fleet.macos")}</th></tr></thead>
              <tbody>
                {#each macs as mac (mac.id)}
                  <tr>
                    <td>{mac.name}</td>
                    <td class="r num">{mac.report?.temperature_c == null ? "–" : fmt.temp(mac.report.temperature_c)}</td>
                    <td class="r num">{mac.report?.energy_today_kwh == null ? "–" : `${fmt.num(mac.report.energy_today_kwh, 2)} kWh`}</td>
                    <td>{mac.report?.drive ? t(`fleet.drive.${mac.report.drive}`) : "–"}</td>
                    <td class="r num">{mac.report ? fmt.num(mac.report.alerts) : "–"}</td>
                    <td class="r num">{mac.report?.macos ?? "–"}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </Card>
      {:else}
        <p class="muted">{t("fleet.alone")}</p>
      {/if}

      <Card title={t("fleet.pair_title")} icon="fleet">
        <p class="sub">{t("fleet.pair_text")}</p>
        <Button kind="primary" onclick={() => (pairing = true)}>{t("fleet.pair")}</Button>
      </Card>
    {/if}

    <Exporters peers={status?.enabled ? status.peers : null} />
  </div>
</div>

{#if pairing && status}<Pairing {status} onclose={() => { pairing = false; void read(); }} />{/if}

{#if leaving}
  <Dialog title={t("fleet.unpair_title", { name: leaving.name })} onclose={() => (leaving = null)}>
    <p>{t("fleet.unpair_text")}</p>
    <div class="buttons">
      <Button onclick={() => (leaving = null)}>{t("apps.cancel")}</Button>
      <Button kind="danger" onclick={unpair}>{t("fleet.unpair")}</Button>
    </div>
  </Dialog>
{/if}

<style>
  input { width: 220px; height: 30px; border-radius: 9px; border: 1px solid var(--line-2); background: var(--card-2); color: var(--text); font: inherit; padding: 0 10px; }
  .macs { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: 14px; }
  .head { display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .head b { font-size: 15px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub { font-size: 12px; margin-bottom: 12px; }
  .bar { display: grid; grid-template-columns: 70px 1fr 52px; align-items: center; gap: 10px; font-size: 12.5px; margin-top: 9px; }
  .track { height: 7px; border-radius: 4px; background: var(--grid); overflow: hidden; }
  .track i { display: block; height: 100%; border-radius: 4px; }
  .bar b { text-align: right; font-weight: 550; }
  .tablewrap { padding: 0 10px; overflow-x: auto; }
  .end { display: flex; justify-content: flex-end; margin-top: 12px; }
  .msg { color: var(--bad); margin: 0; }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 14px; }
</style>
