<script lang="ts">
  import { onMount } from "svelte";
  import { live } from "./lib/stores/live.svelte.ts";
  import { settings } from "./lib/stores/settings.svelte.ts";
  import { fmt } from "./lib/stores/fmt.svelte.ts";
  import { t } from "./lib/stores/i18n.svelte.ts";
  import { getBackend } from "./lib/api.ts";
  import { C } from "./lib/colors.ts";
  import { GRADE } from "./lib/health.ts";
  import type { DriveReport } from "./lib/types.ts";
  import Icon from "./lib/components/ui/Icon.svelte";
  import { diagnosis, sentence } from "./lib/stores/diagnosis.svelte.ts";
  import { quitHelps } from "./lib/diagnosis.ts";
  import { rowsFor } from "./lib/processes.ts";

  let drives = $state.raw<DriveReport[]>([]);
  // A popover is small: only the drives with something to say are listed.
  const readDrives = async () => {
    try { drives = (await (await getBackend()).driveHealth()).filter((d) => d.grade === "attention" || d.grade === "replace"); } catch { drives = []; }
  };

  onMount(() => {
    settings.load();
    live.start();
    void readDrives();
    const timer = setInterval(readDrives, 30 * 60_000);
    // The diagnosis reads a month of history, so it is asked for only while the popover is being looked at.
    let asking: ReturnType<typeof setInterval> | undefined;
    const look = () => {
      void diagnosis.refresh();
      clearInterval(asking);
      asking = setInterval(() => void diagnosis.refresh(), 15_000);
    };
    const leave = () => clearInterval(asking);
    window.addEventListener("focus", look);
    window.addEventListener("blur", leave);
    look();
    return () => {
      clearInterval(timer);
      leave();
      window.removeEventListener("focus", look);
      window.removeEventListener("blur", leave);
      live.dispose();
    };
  });

  const s = $derived(live.snapshot);
  const gpu = $derived(s?.gpus[0]);
  const memPct = $derived(s?.memory?.total ? (s.memory.used / s.memory.total) * 100 : null);
  const bars = $derived(
    [
      { id: "cpu", label: t("nav.cpu"), pct: s?.cpu?.total_pct ?? null, color: C.cpu, note: null },
      { id: "memory", label: t("nav.memory"), pct: memPct, color: C.memory, note: null },
      { id: "gpu", label: t("nav.gpu"), pct: gpu?.utilization_pct ?? null, color: C.gpu, note: null },
      { id: "battery", label: t("overview.battery"), pct: s?.battery?.percent ?? null, color: C.battery, note: s?.battery?.minutes_remaining ? fmt.minutes(s.battery.minutes_remaining) : null },
    ].flatMap((b) => (b.pct == null ? [] : [{ ...b, pct: b.pct }])),
  );
  const heaviest = $derived(rowsFor(live.processes, "apps").sort((a, b) => b.cpu_pct - a.cpu_pct).slice(0, 3));

  // What is slowing the Mac, only when the diagnosis points at something.
  const finding = $derived(diagnosis.value?.findings[0] ?? null);
  const culprit = $derived(finding && quitHelps(finding) && finding.app && live.processes.some((p) => p.app === finding.app) ? finding.app : null);

  const open = async () => (await getBackend()).showMainWindow();
  const askQuit = async () => { if (culprit) await (await getBackend()).quitAsk(culprit); };
  const compact = async () => (await getBackend()).compactOpen();
  const quit = async () => (await getBackend()).quitApp();
</script>

<main>
  <header data-tauri-drag-region>
    <div class="brand"><img src="/logo.svg" alt="" width="22" height="22" /><span>macmetry</span></div>
    {#if s?.thermal_pressure}
      <span class="pill {s.thermal_pressure === 'nominal' ? 'good' : s.thermal_pressure === 'moderate' ? 'warn' : 'bad'}">{t(`thermal.${s.thermal_pressure}`)}</span>
    {/if}
  </header>

  {#if finding}
    <div class="slow" class:serious={finding.severity === "serious"} role="status">
      {culprit ? t("pop.slow_app", { app: culprit }) : sentence(finding)}
    </div>
  {/if}

  <div class="body">
    {#if s}
      <div class="bars">
        {#each bars as bar (bar.id)}
          <div class="bar">
            <span class="label">{bar.label}</span>
            <span class="track" aria-hidden="true"><i style="width:{Math.min(100, Math.max(0, bar.pct))}%;background:{bar.color}"></i></span>
            <b class="num">{fmt.percent(bar.pct)}{#if bar.note}<small> · {bar.note}</small>{/if}</b>
          </div>
        {/each}
      </div>

      {#if drives.length}
        <div class="procs">
          <div class="eyebrow">{t("health.drives")}</div>
          {#each drives.slice(0, 3) as d (d.id)}
            <div class="proc"><span class="pname">{d.model}</span><b><span aria-hidden="true">{GRADE[d.grade].mark}</span> {t(`health.grade.${d.grade}`)}</b></div>
          {/each}
        </div>
      {/if}

      {#if heaviest.length}
        <div class="procs">
          <div class="eyebrow">{t("pop.heaviest")}</div>
          {#each heaviest as row (row.key)}
            <div class="proc"><span class="pname">{row.name}</span><b class="num">{fmt.percent(row.cpu_pct)} · {fmt.bytes(row.memory_bytes)}</b></div>
          {/each}
        </div>
      {/if}
    {/if}
  </div>

  <div class="actions">
    <button type="button" class="primary" onclick={open}><Icon name="overview" size={14} />{t("pop.open")}</button>
    {#if culprit}<button type="button" class="quiet" onclick={askQuit}>{t("pop.quit_app", { app: culprit })}</button>{/if}
  </div>
  <footer>
    <button type="button" class="link" onclick={compact}>{t("compact.open")}</button>
    <button type="button" class="link" onclick={quit}>{t("pop.quit")}</button>
  </footer>
</main>

<style>
  main { height: 100vh; display: flex; flex-direction: column; padding: 12px; gap: 10px; box-sizing: border-box; overflow: hidden; }
  header { display: flex; align-items: center; justify-content: space-between; padding: 2px 4px 0; }
  .brand { display: flex; align-items: center; gap: 8px; font-weight: 650; letter-spacing: -0.01em; }
  .brand img { border-radius: 6px; }
  .slow { padding: 8px 12px; border-radius: 12px; font-weight: 600; font-size: 12.5px; color: var(--warn); background: color-mix(in srgb, var(--warn) 14%, transparent); }
  .slow.serious { color: var(--bad); background: color-mix(in srgb, var(--bad) 14%, transparent); }
  .body { flex: 1; min-height: 0; overflow: hidden; display: flex; flex-direction: column; gap: 10px; }
  .bars { display: flex; flex-direction: column; gap: 9px; padding: 4px 4px 2px; }
  .bar { display: grid; grid-template-columns: 62px 1fr 108px; align-items: center; gap: 10px; font-size: 12.5px; }
  .track { height: 7px; border-radius: 4px; background: color-mix(in srgb, var(--text) 10%, transparent); overflow: hidden; }
  .track i { display: block; height: 100%; border-radius: 4px; }
  .bar b { text-align: right; white-space: nowrap; }
  small { font-weight: 500; color: var(--text-2); }
  .procs { padding: 8px 12px; border-radius: 12px; background: color-mix(in srgb, var(--text) 5%, transparent); display: flex; flex-direction: column; gap: 5px; }
  .proc { display: flex; justify-content: space-between; gap: 12px; font-size: 12.5px; }
  .pname { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .actions { display: flex; gap: 8px; }
  footer { display: flex; justify-content: space-between; }
  button { font: inherit; cursor: pointer; border-radius: 10px; height: 32px; border: 1px solid var(--line-2); }
  .primary { flex: 1; display: flex; align-items: center; justify-content: center; gap: 8px; background: var(--grad); color: #fff; border: 0; font-weight: 600; }
  .primary:hover { filter: brightness(1.08); }
  .quiet { padding: 0 12px; max-width: 55%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; background: color-mix(in srgb, var(--text) 6%, transparent); color: var(--text); }
  .link { height: 22px; padding: 0 4px; border: 0; background: transparent; color: var(--text-2); font-size: 12px; }
  .link:hover { color: var(--text); }
</style>
