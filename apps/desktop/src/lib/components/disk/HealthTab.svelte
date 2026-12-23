<script lang="ts">
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { C } from "../../colors.ts";
  import { daysCovered, ESTIMATE_DAYS, firstToShow, GRADE, lifeLeft, wearPerDay, writtenPerDay } from "../../health.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { i18n, t } from "../../stores/i18n.svelte.ts";
  import type { Column } from "../../table.ts";
  import type { DriveReport, HealthAttribute } from "../../types.ts";
  import LineChart from "../charts/LineChart.svelte";
  import Button from "../ui/Button.svelte";
  import Card from "../ui/Card.svelte";
  import DataTable from "../ui/DataTable.svelte";
  import StatTile from "../ui/StatTile.svelte";

  const EVERY_MS = 30 * 60_000;

  let drives = $state.raw<DriveReport[] | null>(null);
  let error = $state<string | null>(null);
  let chosen = $state<string | null>(null);
  let raw = $state(false);

  async function read() {
    try {
      drives = await (await getBackend()).driveHealth();
      error = null;
      if (!drives.some((d) => d.id === chosen)) chosen = firstToShow(drives);
    } catch (e) {
      error = String(e);
    }
  }

  onMount(() => {
    void read();
    const timer = setInterval(read, EVERY_MS);
    return () => clearInterval(timer);
  });

  const d = $derived(drives?.find((x) => x.id === chosen) ?? null);
  const written = $derived(writtenPerDay(d?.history ?? []));
  const wear = $derived(wearPerDay(d?.history ?? []));
  const covered = $derived(daysCovered(d?.history ?? []));
  const left = $derived(lifeLeft(d?.lifetime?.days_left));

  const day = (ms: number) => new Date(ms).toLocaleDateString(i18n.locale, { day: "2-digit", month: "short", timeZone: "UTC" });

  interface Tile { label: string; value: string; hint: string; tone?: "warn" | "bad" }
  const tiles = $derived.by<Tile[]>(() => {
    if (!d) return [];
    const tile = (key: string, value: string | null, tone?: Tile["tone"]): Tile => ({
      label: t(`health.stat.${key}`),
      value: value ?? t("health.not_reported"),
      hint: t(`health.hint.${key}`),
      tone: value === null ? undefined : tone,
    });
    const n = <T,>(v: T | null, say: (v: T) => string) => (v === null ? null : say(v));
    const bad = d.spare_pct !== null && d.spare_threshold_pct !== null && d.spare_pct < d.spare_threshold_pct;
    const moved = d.media_errors ?? d.reallocated_sectors;
    return [
      tile("used", n(d.percentage_used, (v) => `${v}%`), (d.percentage_used ?? 0) >= 80 ? "warn" : undefined),
      tile("spare", n(d.spare_pct, (v) => `${v}%`), bad ? "bad" : undefined),
      tile("temperature", n(d.temperature_c, (v) => fmt.temp(v)), (d.temperature_c ?? 0) >= 70 ? "warn" : undefined),
      tile("written", n(d.written_bytes, (v) => fmt.disk(v))),
      tile("read", n(d.read_bytes, (v) => fmt.disk(v))),
      tile("hours", n(d.power_on_hours, (v) => t("health.hours", { n: fmt.num(v) }))),
      tile("unsafe", n(d.unsafe_shutdowns, (v) => fmt.num(v))),
      tile(d.media_errors === null && d.reallocated_sectors !== null ? "reallocated" : "errors", n(moved, (v) => fmt.num(v)), (moved ?? 0) > 0 ? "warn" : undefined),
    ];
  });

  const columns = $derived<Column<HealthAttribute>[]>([
    { key: "id", label: "ID", width: 50, right: true, value: (a) => a.id ?? -1, text: (a) => (a.id === null ? "–" : String(a.id)) },
    { key: "name", label: t("health.col.attribute"), width: 200, grow: true, fixed: true, value: (a) => t(`health.attr.${a.key}`) },
    { key: "current", label: t("health.col.current"), width: 80, right: true, value: (a) => a.current ?? -1, text: (a) => (a.current === null ? "–" : String(a.current)) },
    { key: "worst", label: t("health.col.worst"), width: 70, right: true, value: (a) => a.worst ?? -1, text: (a) => (a.worst === null ? "–" : String(a.worst)) },
    { key: "threshold", label: t("health.col.threshold"), width: 80, right: true, value: (a) => a.threshold ?? -1, text: (a) => (a.threshold === null ? "–" : String(a.threshold)) },
    { key: "raw", label: t("health.col.raw"), width: 130, right: true, value: (a) => a.raw },
  ]);

  const size = (x: DriveReport) => `${x.link} · ${fmt.disk(x.size)}`;
</script>

<div class="scroll">
  <div class="stack">
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if drives === null}
      {#if !error}<p class="muted">{t("health.reading")}</p>{/if}
    {:else if !drives.length}
      <p class="muted">{t("health.none")}</p>
    {:else}
      <div class="drives" role="group" aria-label={t("health.drives")}>
        {#each drives as x (x.id)}
          <button type="button" class="card drive" class:on={x.id === chosen} aria-pressed={x.id === chosen} title={x.model} onclick={() => { chosen = x.id; raw = false; }}>
            <span class="verdict {GRADE[x.grade].tone}"><i aria-hidden="true">{GRADE[x.grade].mark}</i>{t(`health.grade.${x.grade}`)}</span>
            <b>{x.model}</b>
            <span class="sub">{size(x)}</span>
            <span class="muted">{x.volumes.join(", ") || t("health.no_volumes")}</span>
          </button>
        {/each}
      </div>

      {#if d}
        {#if d.status.kind !== "read"}
          <Card title={d.model} icon="disk">
            <p><b>{t("health.unreadable")}</b></p>
            <p class="sub">{d.status.kind === "failed" ? d.status.message : t(d.link === "USB" ? "health.usb" : "health.unsupported")}</p>
          </Card>
        {:else}
          <div class="card banner {GRADE[d.grade].tone}" role="status">
            <i aria-hidden="true">{GRADE[d.grade].mark}</i>
            <div>
              <b>{t(`health.grade.${d.grade}`)}</b>
              <div class="sub">
                {#if d.reasons.length}
                  {#each d.reasons as reason (reason)}<div>{t(`health.reason.${reason}`)}</div>{/each}
                  <div>{t(d.grade === "replace" ? "health.do.replace" : "health.do.attention")}</div>
                {:else}{t("health.fine")}{/if}
              </div>
            </div>
            <Button onclick={() => (raw = !raw)}>{t(raw ? "health.back" : "health.attributes")}</Button>
          </div>

          {#if raw}
            <Card title={t("health.attributes_of", { model: d.model })} icon="disk">
              {#key d.id}
                <DataTable id="health.attributes" {columns} rows={d.attributes} rowKey={(a) => `${a.id ?? ""}-${a.key}`} />
              {/key}
            </Card>
          {:else}
            <div class="tiles">
              {#each tiles as tile (tile.label)}
                <div class="card"><StatTile label={tile.label} value={tile.value} hint={tile.hint} tone={tile.tone} /></div>
              {/each}
            </div>

            {#if covered < ESTIMATE_DAYS}
              <Card title={t("health.history")} icon="history">
                <p>{t("health.collecting", { n: covered, of: ESTIMATE_DAYS })}</p>
              </Card>
            {:else}
              <div class="charts">
                <Card title={t("health.written_per_day")} icon="disk">
                  <LineChart times={written.times} unit="bytes" series={[{ key: "written", label: t("health.written_per_day"), color: C.diskWrite, values: written.values }]}
                    height={180} resolutionMs={86_400_000} stamp={day} format={(v) => fmt.disk(v)} label={t("health.written_per_day")} />
                  {#if d.lifetime}<p class="muted">{t("health.average", { size: fmt.disk(d.lifetime.bytes_per_day) })}</p>{/if}
                </Card>
                {#if wear.values.some((v) => v !== null)}
                  <Card title={t("health.wear_over_time")} icon="history">
                    <LineChart times={wear.times} unit="percent" series={[{ key: "wear", label: t("health.stat.used"), color: C.diskRead, values: wear.values }]}
                      height={180} resolutionMs={86_400_000} stamp={day} label={t("health.wear_over_time")} />
                    {#if left}<p class="muted">{t(`health.left.${left.key}`, { n: left.n })}</p>{/if}
                  </Card>
                {/if}
              </div>
            {/if}
          {/if}
        {/if}
      {/if}
    {/if}
  </div>
</div>

<style>
  .drives { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; }
  .drive { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; text-align: left; cursor: pointer; min-width: 0; }
  .drive > * { max-width: 100%; overflow-wrap: anywhere; }
  .drive > b, .drive > .muted { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .drive.on { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent) inset; }
  .verdict { display: inline-flex; align-items: center; gap: 6px; font-weight: 650; }
  i { font-style: normal; font-weight: 700; display: inline-grid; place-items: center; width: 18px; height: 18px; flex: none; border-radius: 50%; border: 1.5px solid currentColor; font-size: 11px; }
  .good i, .verdict.good { color: var(--good); } .warn i, .verdict.warn { color: var(--warn); } .bad i, .verdict.bad { color: var(--bad); } .none i, .verdict.none { color: var(--text-3); }
  .banner { display: flex; align-items: center; gap: 14px; }
  .banner > div { flex: 1; min-width: 0; }
  .banner.warn { border-color: var(--warn); } .banner.bad { border-color: var(--bad); }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 10px; }
  .charts { display: grid; grid-template-columns: repeat(auto-fit, minmax(340px, 1fr)); gap: 10px; }
  p { margin: 4px 0; }
  .error { color: var(--bad); user-select: text; -webkit-user-select: text; }
</style>
