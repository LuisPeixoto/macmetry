<script lang="ts">
  // Energy and battery: what the Mac draws and what that adds up to, the battery and its past, which apps used the
  // energy and what keeps the Mac from sleeping. What this Mac does not report is left out.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { midnight } from "../../app.ts";
  import { C } from "../../colors.ts";
  import { cost, evenly, localDay, totals, type Total } from "../../energy.ts";
  import { duration } from "../../format.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { nav } from "../../stores/nav.svelte.ts";
  import { settings } from "../../stores/settings.svelte.ts";
  import type { AppEnergy, BatteryDay, DayEnergy, Drain, KeepingAwake, Point } from "../../types.ts";
  import LineChart from "../charts/LineChart.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";
  import AppIcon from "../ui/AppIcon.svelte";
  import Card from "../ui/Card.svelte";
  import Details from "../ui/Details.svelte";
  import StatTile from "../ui/StatTile.svelte";

  const DAY = 86400_000;
  const STEP = 5 * 60_000;
  const offset = -new Date().getTimezoneOffset() * 60_000;

  let days = $state.raw<DayEnergy[]>([]);
  let apps = $state.raw<AppEnergy[]>([]);
  let charge = $state.raw<Point[]>([]);
  let health = $state.raw<BatteryDay[]>([]);
  let drain = $state.raw<Drain | null>(null);
  let awake = $state.raw<KeepingAwake[] | null>(null);
  let now = $state(Date.now());

  const b = $derived(live.snapshot?.battery ?? null);
  const hasBattery = $derived(b !== null);

  onMount(() => {
    const load = async () => {
      const backend = await getBackend();
      const at = Date.now();
      // Each part stands on its own: a history that cannot be read does not hide what the others say.
      const [perDay, perApp, series, past, going] = await Promise.all([
        backend.dailyEnergy(offset).catch(() => []),
        backend.appEnergy(midnight(at), at).catch(() => []),
        backend.queryHistory(["battery.percent"], midnight(at), at, 288).catch(() => []),
        backend.batteryHistory().catch(() => []),
        backend.batteryDrain().catch(() => null),
      ]);
      [days, apps, charge, health, drain, now] = [perDay, perApp, series[0]?.points ?? [], past, going, at];
    };
    const look = async () => {
      try { awake = await (await getBackend()).keepingAwake(); } catch { awake = null; }
      now = Date.now();
    };
    void load();
    void look();
    const timers = [setInterval(load, 60_000), setInterval(look, 10_000)];
    return () => timers.forEach(clearInterval);
  });

  const sum = $derived(totals(days, localDay(now, offset)));
  const price = $derived(settings.value.kwh_price);
  const currency = $derived(settings.value.currency);
  const energy = (total: Total | null) => (total ? fmt.energy(total.kwh * 3600_000) : "–");
  const money = (kwh: number | null) => {
    const value = cost(kwh, price);
    return value === null ? "" : fmt.money(value, currency);
  };
  const parts = (total: Total | null) => (total?.partial ? t("energy.parts_only") : "");
  const note = (...words: string[]) => words.filter(Boolean).join(" · ") || undefined;

  const watts = $derived(live.snapshot?.power?.system_w ?? live.snapshot?.power?.parts_w ?? null);
  const wholeMac = $derived(live.snapshot?.power?.system_w != null);
  const since = $derived(drain?.on_battery_since_ms && b && !b.on_ac_power ? duration(Math.max(0, now - drain.on_battery_since_ms) / 1000) : null);
  const subtitle = $derived(!b ? "" : since ? t("battery.on_for", { time: since }) : t(`battery.state.${b.state}`));
  const perHour = (value: number) => t("battery.per_hour", { n: fmt.num(value, value < 10 ? 1 : 0) });
  const remaining = $derived(!b?.minutes_remaining ? null : t(b.state === "charging" ? "battery.until_full" : "battery.left", { time: fmt.minutes(b.minutes_remaining) }));

  const timeline = $derived(evenly(charge, now - DAY, now, STEP));
  const worn = $derived(health.filter((d) => d.health_pct !== null && d.day > localDay(now, 0) - 365));
  const recorded = $derived(days.slice(-30));
  const shortDate = (ms: number) => new Date(ms).toLocaleDateString(undefined, { day: "2-digit", month: "2-digit" });
  const month = (ms: number) => new Date(ms).toLocaleDateString(undefined, { month: "short", year: "2-digit" });
  const pidOf = (name: string) => live.processes.find((p) => p.app === name)?.pid ?? -1;
</script>

{#snippet perDay()}
  <Card title={t("energy.per_day")}>
    {#if recorded.length}
      <LineChart times={recorded.map((d) => d.day * DAY - offset + DAY / 2)} unit="level" height={180} legend={false} resolutionMs={DAY} label={t("energy.per_day")}
        stamp={shortDate} format={(v) => fmt.energy(v * 3600_000)}
        series={[{ key: "kwh", label: t("energy.energy"), color: C.battery, values: recorded.map((d) => d.kwh) }]} />
    {:else}
      <p class="muted">{t(settings.value.record_history ? "energy.no_history" : "energy.not_recording")}</p>
    {/if}
  </Card>
{/snippet}

<ViewHeader title={t("nav.battery")} {subtitle}>
  {#snippet actions()}
    {#if b?.adapter_w != null}<span class="chip">{t("battery.charger_chip", { watts: fmt.watts(b.adapter_w) })}</span>{/if}
  {/snippet}
</ViewHeader>

<div class="scroll">
<div class="stack">
  <div class="tiles">
    {#if b}
      <Card><StatTile label={t("battery.now")} value={fmt.percent(b.percent)} hint={remaining ?? t(`battery.state.${b.state}`)} tone={b.percent < 15 && !b.on_ac_power ? "bad" : undefined} /></Card>
      {#if b.health_pct != null}
        <Card><StatTile label={t("battery.health")} value={fmt.percent(b.health_pct)} tone={b.health_pct < 80 ? "warn" : "good"}
          hint={b.capacity_mah !== null && b.design_mah !== null ? t("battery.of_design", { now: fmt.num(b.capacity_mah), design: fmt.num(b.design_mah) }) : t("battery.health_hint")} /></Card>
      {/if}
      {#if b.cycle_count != null}
        <Card><StatTile label={t("battery.cycles")} value={fmt.num(b.cycle_count)} hint={since ? t("battery.last_charge", { time: since }) : undefined} /></Card>
      {/if}
    {:else}
      {#if watts !== null}<Card><StatTile label={t("energy.power_now")} value={fmt.watts(watts)} hint={wholeMac ? undefined : t("energy.parts_only")} /></Card>{/if}
      <Card><StatTile label={t("energy.today")} value={energy(sum.today)} hint={note(money(sum.today?.kwh ?? null), parts(sum.today))} /></Card>
    {/if}
    {#if price !== null && sum.month}
      <Card><StatTile label={t("energy.month_cost")} value={money(sum.month.kwh)} hint={note(energy(sum.month), parts(sum.month))} /></Card>
    {:else}
      <Card><StatTile label={t("energy.month")} value={energy(sum.month)} hint={note(parts(sum.month))} /></Card>
    {/if}
    {#if hasBattery && drain && (drain.screen_on_pct_per_hour !== null || drain.asleep_pct_per_hour !== null)}
      <Card><StatTile label={t("battery.drain_screen")} value={drain.screen_on_pct_per_hour === null ? "–" : perHour(drain.screen_on_pct_per_hour)}
        hint={drain.asleep_pct_per_hour === null ? undefined : t("battery.drain_asleep", { rate: perHour(drain.asleep_pct_per_hour) })} /></Card>
    {/if}
  </div>

  {#if sum.month?.partial}<p class="note muted">{t("energy.parts_note")}</p>{/if}

  {#if hasBattery && (timeline.times.length > 1 || worn.length > 1)}
    <div class="pair wide">
      {#if timeline.times.length > 1}
        <Card title={t("battery.timeline")}>
          <LineChart times={timeline.times} unit="percent" height={170} legend={false} resolutionMs={STEP} label={t("battery.timeline")}
            series={[{ key: "charge", label: t("metric.battery.percent"), color: C.battery, values: timeline.values }]} />
        </Card>
      {/if}
      {#if worn.length > 1}
        <Card title={t("battery.health_over")}>
          <LineChart times={worn.map((d) => d.day * DAY + DAY / 2)} unit="percent" height={170} legend={false} resolutionMs={DAY} label={t("battery.health_over")} stamp={month}
            series={[{ key: "health", label: t("battery.health"), color: C.memory, values: worn.map((d) => d.health_pct) }]} />
        </Card>
      {/if}
    </div>
  {:else if !hasBattery}
    {@render perDay()}
  {/if}

  <div class="pair">
    {#if apps.length}
      <Card title={t("energy.by_app")}>
        <table>
          <thead><tr><th>{t("energy.app")}</th><th>{t("energy.energy")}</th><th>{t("energy.average")}</th>{#if price !== null}<th>{t("energy.cost")}</th>{/if}</tr></thead>
          <tbody>
            {#each apps as a (a.name)}
              <tr>
                <td><AppIcon pid={pidOf(a.name)} name={a.name} /><button type="button" class="link" onclick={() => nav.openApp(a.name)}>{a.name}</button></td>
                <td class="num">{fmt.energy(a.energy_j)}</td>
                <td class="num">{a.seconds ? fmt.watts(a.energy_j / a.seconds) : "–"}</td>
                {#if price !== null}<td class="num">{money(a.energy_j / 3600_000)}</td>{/if}
              </tr>
            {/each}
          </tbody>
        </table>
      </Card>
    {/if}
    {#if awake}
      <Card title={t("awake.title")}>
        {#if awake.length}
          <table>
            <thead><tr><th>{t("energy.app")}</th><th class="words">{t("awake.keeps")}</th><th class="words">{t("awake.reason")}</th><th>{t("awake.since")}</th></tr></thead>
            <tbody>
              {#each awake as k (`${k.is_app}:${k.app}`)}
                <tr>
                  <td><AppIcon pid={k.pid} name={k.app} />{k.app}</td>
                  <td class="words">{k.kinds.map((kind) => t(`awake.kind.${kind}`)).join(", ")}</td>
                  <td class="words reason" title={k.reason ?? ""}>{k.reason ?? "–"}</td>
                  <td class="num">{k.since_ms === null ? "–" : duration(Math.max(0, now - k.since_ms) / 1000)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <p class="muted">{t("awake.none")}</p>
        {/if}
      </Card>
    {/if}
  </div>

  {#if b}
    <Details id="energy">
      <div class="pair">
        <Card title={t("battery.status")}>
          <div class="tiles">
            <StatTile label={t("battery.status")} value={t(`battery.state.${b.state}`)} hint={b.on_ac_power ? t("battery.plugged") : t("battery.unplugged")} />
            <StatTile label={t("energy.today")} value={energy(sum.today)} hint={note(money(sum.today?.kwh ?? null), parts(sum.today))} />
            {#if b.power_w != null}<StatTile label={t("battery.power")} value={fmt.watts(Math.abs(b.power_w))} hint={b.power_w < 0 ? t("battery.draining") : t("battery.charging_power")} />{/if}
            {#if watts !== null}<StatTile label={t("energy.power_now")} value={fmt.watts(watts)} hint={wholeMac ? undefined : t("energy.parts_only")} />{/if}
            {#if b.temperature_c != null}<StatTile label={t("battery.temperature")} value={fmt.temp(b.temperature_c)} />{/if}
            {#if b.voltage_v != null}<StatTile label={t("battery.voltage")} value="{fmt.num(b.voltage_v, 2)} V" />{/if}
          </div>
        </Card>
        {#if b.cell_voltages_v.length}
          <Card title={t("battery.cells")}>
            <dl>
              {#each b.cell_voltages_v as volts, i (i)}<div><dt class="muted">{t("battery.cell", { n: i + 1 })}</dt><dd class="num">{fmt.num(volts, 2)} V</dd></div>{/each}
            </dl>
          </Card>
        {/if}
      </div>
      {@render perDay()}
    </Details>
  {/if}
</div>
</div>

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(160px, 1fr)); gap: 14px; }
  .pair { display: grid; grid-template-columns: repeat(auto-fit, minmax(380px, 1fr)); gap: 14px; }
  .chip { display: inline-block; padding: 3px 10px; border-radius: 99px; font-size: 12px; background: var(--card-2); border: 1px solid var(--line); color: var(--text-2); white-space: nowrap; }
  .note { font-size: 12px; margin: 0 4px; }
  p { margin: 0; }
  table { width: 100%; border-collapse: collapse; font-size: 12.5px; }
  th { text-align: right; font-size: 11px; font-weight: 600; color: var(--text-3); padding: 0 0 6px 10px; }
  td { text-align: right; padding: 6px 0 6px 10px; border-top: 1px solid var(--line); white-space: nowrap; }
  th:first-child, td:first-child { text-align: left; padding-left: 0; }
  th.words, td.words { text-align: left; }
  .reason { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 200px; user-select: text; -webkit-user-select: text; }
  .link { border: 0; background: transparent; padding: 0; font: inherit; color: inherit; cursor: pointer; }
  .link:hover { text-decoration: underline; }
  dl { margin: 0; }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 5px 0; border-top: 1px solid var(--line); font-size: 12.5px; }
  dd { margin: 0; }
</style>
