<script lang="ts">
  // What is plugged in, what runs slower than it could, and the batteries of wireless accessories.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { i18n, t } from "../../stores/i18n.svelte.ts";
  import { linkSpeed } from "../../network.ts";
  import { batteryTiles, deviceRows } from "../../peripherals.ts";
  import type { Peripherals } from "../../types.ts";
  import Card from "../ui/Card.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";

  let found = $state.raw<Peripherals | null>(null);
  let error = $state("");

  onMount(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    // Never on top of itself: asking the Bluetooth tool can take a few seconds.
    const run = async () => {
      try { found = await (await getBackend()).peripherals(); error = ""; } catch (e) { error = String(e); }
      if (!stopped) timer = setTimeout(run, 15_000);
    };
    void run();
    return () => { stopped = true; clearTimeout(timer); };
  });

  const tiles = $derived(batteryTiles(found?.accessories ?? []));
  const table = $derived(found ? deviceRows(found) : []);
  const speed = (mbps: number | null) => (mbps === null ? "–" : linkSpeed(mbps * 1e6, i18n.locale));
  const named = (name: string) => name || t("dev.unnamed");
</script>

<ViewHeader title={t("nav.peripherals")} subtitle={t("dev.subtitle")} />

<div class="scroll">
  <div class="stack">
    {#if error}<p class="msg">{error}</p>{/if}

    {#if tiles.length}
      <div class="batteries">
        {#each tiles as b (b.key)}
          <Card>
            <div class="eyebrow">{b.part ? t(`dev.${b.part}`, { name: named(b.name) }) : named(b.name)}</div>
            <div class="level num">{fmt.percent(b.percent)}</div>
            <div class="bar"><i class={b.tone} style="width: {b.percent}%"></i></div>
          </Card>
        {/each}
      </div>
    {/if}

    {#each found?.slow ?? [] as s, i (i)}
      <div class="warning" role="status">
        <b>{t("dev.slow", { name: named(s.name) })}</b>
        {t("dev.slow_text", { supports: speed(s.supports_mbps), speed: speed(s.speed_mbps) })}
        {s.hub === null ? t("dev.slow_port") : t("dev.slow_hub", { hub: named(s.hub) })}
      </div>
    {/each}

    {#if table.length}
      <Card title={t("dev.connected")} icon="peripherals" pad={false}>
        <div class="tablewrap">
          <table class="table">
            <thead><tr><th>{t("dev.device")}</th><th>{t("dev.type")}</th><th class="r">{t("dev.supports")}</th><th class="r">{t("dev.speed")}</th><th>{t("dev.port")}</th></tr></thead>
            <tbody>
              {#each table as d (d.key)}
                <tr>
                  <td>{named(d.name)}{#if d.vendor}<span class="muted">{` · ${d.vendor}`}</span>{/if}</td>
                  <td>{t(`dev.${d.type}`)}</td>
                  <td class="r num">{speed(d.supports_mbps)}</td>
                  <td class="r num" class:slow={d.slow}>{speed(d.speed_mbps)}</td>
                  <td>{d.type === "thunderbolt" ? "–" : d.hub === null ? t("dev.direct") : named(d.hub)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          <p class="muted note">{t("dev.note")}</p>
        </div>
      </Card>
    {:else if found && !tiles.length}
      <EmptyState icon="peripherals" title={t("dev.none")} />
    {/if}
  </div>
</div>

<style>
  .batteries { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 14px; }
  .level { font-size: 28px; font-weight: 600; }
  .bar { height: 7px; border-radius: 4px; background: var(--line); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 4px; }
  .good { background: var(--good); } .warn { background: var(--warn); } .bad { background: var(--bad); }
  .warning { border: 1px solid var(--warn); border-radius: var(--radius); padding: 12px 16px; background: var(--card); }
  .tablewrap { overflow-x: auto; padding: 12px 18px 16px; }
  .table th, .table td { padding-right: 16px; }
  td.slow { color: var(--warn); font-weight: 600; }
  .note { font-size: 12px; margin: 10px 0 0; }
</style>
