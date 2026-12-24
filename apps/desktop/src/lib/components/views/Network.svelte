<script lang="ts">
  // The connection, what moves over it and which app is behind it.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { i18n, t } from "../../stores/i18n.svelte.ts";
  import { nav } from "../../stores/nav.svelte.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import { C } from "../../colors.ts";
  import { align } from "../../history.ts";
  import { grouped, linkSpeed, longer, rows, totals } from "../../network.ts";
  import type { AppSpeed, Connection, Latency, NetworkLink, NetworkUsage } from "../../types.ts";
  import Card from "../ui/Card.svelte";
  import Button from "../ui/Button.svelte";
  import Details from "../ui/Details.svelte";
  import StatTile from "../ui/StatTile.svelte";
  import LineChart from "../charts/LineChart.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";

  let apps = $state.raw<AppSpeed[] | null>([]);
  let usage = $state.raw<NetworkUsage | null>(null);
  let link = $state.raw<NetworkLink | null>(null);
  let latency = $state.raw<Latency | null>(null);
  let hour = $state.raw<{ times: number[]; values: (number | null)[][]; resolution: number }>({ times: [], values: [[], []], resolution: 1000 });
  let peak = $state.raw<(number | null)[]>([null, null]);
  let chosen = $state("");
  let connections = $state.raw<Connection[]>([]);
  let error = $state("");

  const METRICS = ["net.rx_bps", "net.tx_bps"];

  async function fast() {
    const backend = await getBackend();
    apps = await backend.networkApps();
    if (chosen) connections = await backend.networkConnections(chosen);
  }
  async function slow() {
    const backend = await getBackend();
    const now = Date.now();
    const midnight = new Date(now).setHours(0, 0, 0, 0);
    const [found, series, today, recorded] = await Promise.all([
      backend.networkLink(),
      backend.queryHistory(METRICS, now - 3600_000, now, 360),
      backend.queryHistory(METRICS, midnight, Math.max(now, midnight + 1000), 2),
      backend.networkUsage(),
    ]);
    link = found;
    usage = recorded;
    const shared = align(series);
    hour = { times: shared.times, values: shared.avg, resolution: shared.resolutionMs };
    peak = today.map((s) => (s.points.length ? Math.max(...s.points.map((p) => p.max)) : null));
    latency = await backend.networkLatency();
  }

  /** Runs a reading now and then, never on top of itself. */
  function every(ms: number, read: () => Promise<void>) {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const run = async () => {
      try { await read(); error = ""; } catch (e) { error = String(e); }
      if (!stopped) timer = setTimeout(run, ms);
    };
    void run();
    return () => { stopped = true; clearTimeout(timer); };
  }
  onMount(() => {
    const stops = [every(2000, fast), every(10_000, slow)];
    return () => {
      for (const stop of stops) stop();
      void getBackend().then((b) => b.stopNetwork());
    };
  });

  async function open(name: string) {
    chosen = chosen === name ? "" : name;
    connections = [];
    if (chosen) connections = await (await getBackend()).networkConnections(chosen);
  }

  const all = $derived(live.snapshot?.network?.interfaces ?? []);
  const external = $derived(all.filter((i) => i.kind !== "loopback"));
  // Quiet virtual interfaces (VPN tunnels, bridges) would bury the ones that carry traffic, so they sit behind the active ones.
  const interfaces = $derived([...all].sort((a, b) => Number(b.up) - Number(a.up) || b.rx_bps + b.tx_bps - (a.rx_bps + a.tx_bps) || a.name.localeCompare(b.name)));
  const table = $derived(rows(apps ?? [], usage));
  const total = $derived(totals(usage));
  const recording = $derived(settings.value.record_history && settings.value.record_apps);
  const kind = $derived(link?.kind ? t(`net.kind.${link.kind}`) : "");
  const subtitle = $derived(!link ? "" : link.interface ? t("net.connected", { kind: kind || link.interface }) : t("net.offline"));
  const chart = $derived(longer(hour.times, live.times) ? hour : { times: live.times, values: METRICS.map((m) => live.series[m] ?? []), resolution: 1000 });
  const ms = (v: number | null | undefined) => (v === null || v === undefined ? t("net.no_answer") : t("net.ms", { v: fmt.num(v, v < 10 ? 1 : 0) }));
  // A day number is a calendar day, so it is written without moving it to the local time zone.
  const day = (n: number) => fmt.date(n * 86400_000, { day: "numeric", month: "short", timeZone: "UTC" });
  const size = (v: number | null) => (v === null ? "–" : fmt.disk(v));
  const speed = (v: number | null) => (v === null ? "–" : fmt.rate(v));
</script>

<ViewHeader title={t("nav.network")} {subtitle} />

<div class="scroll">
  <div class="stack">
    {#if error}<p class="msg">{error}</p>{/if}
    <Card>
      <div class="tiles">
        <StatTile label={t("overview.download")} value={fmt.rate(external.reduce((a, i) => a + i.rx_bps, 0))} hint={peak[0] === null ? undefined : t("net.max_today", { v: fmt.rate(peak[0]) })} />
        <StatTile label={t("overview.upload")} value={fmt.rate(external.reduce((a, i) => a + i.tx_bps, 0))} hint={peak[1] === null ? undefined : t("net.max_today", { v: fmt.rate(peak[1]) })} />
        {#if total}<StatTile label={t("net.today")} value={fmt.disk(total.today)} hint={t("net.month_total", { v: fmt.disk(total.month) })} />{/if}
        <div>
          <StatTile label={t("net.latency")} value={latency ? ms(latency.router_ms) : t("net.probe_off")} hint={latency ? (latency.dns_ms === null ? t("net.latency_on") : t("net.latency_dns", { v: ms(latency.dns_ms) })) : undefined} />
          {#if !settings.value.network_probe}<button class="link" onclick={() => (nav.view = "settings")}>{t("net.probe_turn_on")}</button>{/if}
        </div>
        {#if link?.wifi}
          <StatTile label={t("net.signal")} value="{fmt.num(link.wifi.rssi_dbm)} dBm" tone={link.wifi.rssi_dbm >= -67 ? "good" : link.wifi.rssi_dbm >= -75 ? "warn" : "bad"}
            hint={[link.wifi.noise_dbm === null ? "" : t("net.noise", { v: fmt.num(link.wifi.noise_dbm) }), link.wifi.channel === null ? "" : t("net.channel", { v: link.wifi.channel })].filter(Boolean).join(" · ")} />
        {/if}
      </div>
    </Card>

    <div class="two">
      <Card title={t("net.traffic")} icon="network">
        <LineChart times={chart.times} height={210} unit="bytes_per_second" label={t("net.traffic")} resolutionMs={chart.resolution}
          series={[
            { key: "rx", label: t("overview.download"), color: C.netDown, values: chart.values[0] ?? [] },
            { key: "tx", label: t("overview.upload"), color: C.netUp, values: chart.values[1] ?? [] },
          ]} />
      </Card>
      <Card title={t("net.connection")} icon="network">
        {#if link?.interface}
          <dl>
            <div><dt>{t("net.interface")}</dt><dd>{link.interface}{kind ? ` · ${kind}` : ""}</dd></div>
            {#if link.link_bps}<div><dt>{t("net.link")}</dt><dd>{linkSpeed(link.link_bps, i18n.locale)}</dd></div>{/if}
            {#if link.router}<div><dt>{t("net.router")}</dt><dd class="select">{link.router}</dd></div>{/if}
            {#if link.dns.length}<div><dt>{t("net.dns")}</dt><dd class="select">{link.dns.join(" · ")}</dd></div>{/if}
            <div><dt>{t("net.vpn")}</dt><dd>{link.vpn.length ? t("net.vpn_on", { v: link.vpn.join(", ") }) : t("net.vpn_off")}</dd></div>
            {#if link.wifi?.channel}<div><dt>{t("net.wifi")}</dt><dd>{[String(link.wifi.channel), link.wifi.band_ghz ? `${fmt.num(link.wifi.band_ghz, link.wifi.band_ghz % 1 ? 1 : 0)} GHz` : "", link.wifi.width_mhz ? `${link.wifi.width_mhz} MHz` : ""].filter(Boolean).join(" · ")}</dd></div>{/if}
            {#if link.wifi?.rate_mbps}<div><dt>{t("net.rate")}</dt><dd>{linkSpeed(link.wifi.rate_mbps * 1e6, i18n.locale)}</dd></div>{/if}
          </dl>
        {:else}
          <p class="muted">{t("net.offline")}</p>
        {/if}
      </Card>
    </div>

    {#if apps !== null}
      <Card title={t("net.by_app")} icon="processes" pad={false}>
        <div class="tablewrap">
          {#if table.length}
            <table class="table">
              <thead><tr><th>{t("net.app")}</th><th class="r">{t("net.down_now")}</th><th class="r">{t("net.up_now")}</th>{#if total}<th class="r">{t("net.today")}</th><th class="r">{t("net.month")}</th>{/if}<th class="r">{t("net.connections")}</th></tr></thead>
              <tbody>
                {#each table as r (r.key)}
                  <tr>
                    <td><button class="link name" aria-expanded={chosen === r.name} title={t("net.open", { app: r.name })} onclick={() => open(r.name)}>{r.name}</button></td>
                    <td class="r num">{speed(r.rx_bps)}</td><td class="r num">{speed(r.tx_bps)}</td>
                    {#if total}<td class="r num">{size(r.today)}</td><td class="r num">{size(r.month)}</td>{/if}
                    <td class="r num">{r.connections || "–"}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {:else}
            <p class="muted">{t("net.no_apps")}</p>
          {/if}
          {#if !recording}<p class="muted note">{t("net.no_record")}</p>
          {:else if usage?.since_day && usage.since_day > usage.month_day}<p class="muted note">{t("net.since", { v: day(usage.since_day) })}</p>{/if}
        </div>
      </Card>
    {/if}

    {#if chosen}
      <Card title={t("net.open_title", { app: chosen })} icon="network">
        {#snippet actions()}<Button onclick={() => open(chosen)}>{t("net.close")}</Button>{/snippet}
        {#if connections.length}
          <ul class="select">
            {#each grouped(connections) as c (`${c.protocol} ${c.address} ${c.port}`)}<li class="num">{c.protocol} · {c.address.includes(":") ? `[${c.address}]` : c.address}:{c.port}{c.count > 1 ? ` ×${c.count}` : ""}</li>{/each}
          </ul>
        {:else}<p class="muted">{t("net.none_open")}</p>{/if}
        <p class="muted note">{t("net.open_note")}</p>
      </Card>
    {/if}

    <Details id="network" title={t("net.interfaces")}>
      <Card pad={false}>
        <div class="tablewrap">
          <table class="table">
            <thead><tr><th>{t("net.interface")}</th><th>{t("net.kind")}</th><th class="r">{t("overview.download")}</th><th class="r">{t("overview.upload")}</th><th class="r">{t("net.total_in")}</th><th class="r">{t("net.total_out")}</th><th class="r">{t("net.packets")}</th><th class="r">{t("net.errors")}</th><th>{t("net.addresses")}</th></tr></thead>
            <tbody>
              {#each interfaces as i (i.name)}
                <tr class:quiet={!i.up}>
                  <td><b>{i.name}</b></td>
                  <td>{t(`net.kind.${i.kind}`)}{#if !i.up} <span class="muted">· {t("net.down")}</span>{/if}</td>
                  <td class="r num">{fmt.rate(i.rx_bps)}</td><td class="r num">{fmt.rate(i.tx_bps)}</td>
                  <td class="r num">{fmt.disk(i.rx_total)}</td><td class="r num">{fmt.disk(i.tx_total)}</td>
                  <td class="r num">{fmt.num(i.rx_packets_ps + i.tx_packets_ps)}/s</td><td class="r num">{fmt.num(i.rx_errors + i.tx_errors)}</td>
                  <td class="sub addr">{i.addresses.length ? i.addresses.join(", ") : "–"}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </Card>
    </Details>
  </div>
</div>

<style>
  .two { display: grid; grid-template-columns: minmax(0, 1.7fr) minmax(0, 1fr); gap: 14px; }
  @media (max-width: 1080px) { .two { grid-template-columns: minmax(0, 1fr); } }
  .tablewrap { overflow-x: auto; padding: 12px 18px 16px; }
  .table th, .table td { padding-right: 16px; }
  .quiet { opacity: 0.55; }
  .addr { max-width: 280px; overflow: hidden; text-overflow: ellipsis; }
  .addr, .select { user-select: text; -webkit-user-select: text; }
  dl { margin: 0; }
  dl div { display: flex; justify-content: space-between; gap: 12px; padding: 6px 0; border-top: 1px solid var(--border); }
  dt { color: var(--text-2); }
  dd { margin: 0; text-align: right; overflow-wrap: anywhere; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { padding: 3px 0; }
  .link { background: none; border: 0; padding: 0; color: var(--accent); cursor: pointer; font: inherit; font-size: 12px; }
  .name { color: var(--text); font-size: inherit; text-align: left; }
  .name:hover { color: var(--accent); }
  .note { font-size: 12px; margin: 10px 0 0; }
</style>
