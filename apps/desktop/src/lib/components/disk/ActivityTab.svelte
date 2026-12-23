<script lang="ts">
  import { onMount } from "svelte";
  import { getDisk } from "../../disk/api.ts";
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { i18n, t } from "../../stores/i18n.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { C } from "../../colors.ts";
  import type { DiskProcess, FileEvent } from "../../disk/types.ts";
  import LineChart from "../charts/LineChart.svelte";
  import Button from "../ui/Button.svelte";
  import Dialog from "./Dialog.svelte";

  /** The newest events kept on screen. */
  const SHOWN = 400;
  const POINTS = 60;

  let processes = $state.raw<DiskProcess[] | null>(null);
  let open = $state<string | null>(null);
  let asking = $state(false);
  let tracing = $state(false);
  let paused = $state(false);
  let left = $state(0);
  let ended = $state<"cancelled" | "time_up" | null>(null);
  let events = $state.raw<(FileEvent & { key: number })[]>([]);
  let counter = 0;

  const d = $derived(live.snapshot?.disks);
  const read = $derived(d?.io.reduce((a, x) => a + x.read_bps, 0) ?? 0);
  const write = $derived(d?.io.reduce((a, x) => a + x.write_bps, 0) ?? 0);

  // Each loop waits for its answer before asking again, so slow answers never pile up.
  let alive = true;
  let readings = 0;
  async function watchProcesses() {
    while (alive) {
      if (!tracing) {
        try {
          const next = await (await getDisk()).activity();
          // The first reading has nothing to compare with, so it is not shown.
          if (readings++ > 0) processes = next;
        } catch (e) { store.error = String(e); }
      }
      await new Promise((r) => setTimeout(r, processes === null ? 800 : 2000));
    }
  }

  async function follow() {
    const disk = await getDisk();
    while (alive && tracing) {
      const status = await disk.traceRead();
      if (status.events.length && !paused) {
        const fresh = status.events.map((e) => ({ ...e, key: ++counter })).reverse();
        events = [...fresh, ...events].slice(0, SHOWN);
      }
      left = status.left;
      if (!status.running) {
        tracing = false;
        if (status.error) store.error = status.error;
        ended = status.end === "stopped" ? null : status.end;
        break;
      }
      await new Promise((r) => setTimeout(r, 500));
    }
  }

  async function start() {
    asking = false;
    store.error = "";
    ended = null;
    events = [];
    paused = false;
    try {
      await (await getDisk()).traceStart(i18n.lang);
      tracing = true;
      await follow();
    } catch (e) { tracing = false; store.error = String(e); }
  }

  async function stop() {
    await (await getDisk()).traceStop();
  }

  onMount(() => {
    alive = true;
    void watchProcesses();
    // Leaving the tab or hiding the window ends the trace.
    const hidden = () => { if (document.hidden && tracing) void stop(); };
    document.addEventListener("visibilitychange", hidden);
    return () => {
      alive = false;
      document.removeEventListener("visibilitychange", hidden);
      if (tracing) void stop();
    };
  });

  const clock = (s: number) => `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
</script>

<div class="scroll">
  <div class="stack">
    <div class="top">
      <div class="card now">
        <div class="eyebrow">{t("disk.act.reading")}</div>
        <div class="big num">{fmt.rate(read)}</div>
        <div class="eyebrow second">{t("disk.act.writing")}</div>
        <div class="big num">{fmt.rate(write)}</div>
      </div>
      <div class="card chart">
        <LineChart times={live.times.slice(-POINTS)} height={130} unit="bytes_per_second" label={t("disk.throughput")}
          series={[
            { key: "r", label: t("overview.read"), color: C.diskRead, values: (live.series["disk.read_bps"] ?? []).slice(-POINTS) },
            { key: "w", label: t("overview.write"), color: C.diskWrite, values: (live.series["disk.write_bps"] ?? []).slice(-POINTS) },
          ]} />
      </div>
    </div>

    {#if tracing}
      <div class="card banner on" role="status">
        <i></i>
        <div class="text"><b>{t("disk.act.full_on")}</b> <span class="muted">· {t("disk.act.full_left", { time: clock(left) })}</span></div>
        <Button onclick={() => (paused = !paused)}>{paused ? t("disk.act.resume") : t("disk.act.pause")}</Button>
        <Button kind="danger" onclick={stop}>{t("disk.act.stop")}</Button>
      </div>
      <div class="card">
        {#if !events.length}
          <p class="muted">{t("disk.act.waiting")}</p>
        {:else}
          <table class="table events">
            <thead><tr><th>{t("disk.act.time")}</th><th>{t("disk.act.who")}</th><th>{t("disk.act.action")}</th><th>{t("disk.act.file")}</th><th class="r">{t("disk.act.bytes")}</th><th class="r">{t("disk.act.from")}</th></tr></thead>
            <tbody>
              {#each events as e (e.key)}
                <tr>
                  <td class="muted num">{e.time.slice(0, 8)}</td>
                  <td class="who" title={e.process}>{e.service ? `${t(`disk.service.${e.service}`)} (${e.process})` : e.process}</td>
                  <td>{e.op === "read" ? t("disk.act.read") : t("disk.act.write")}</td>
                  <td class="file" title={e.path}><bdi>{e.path}</bdi></td>
                  <td class="r num">{fmt.disk(e.bytes)}</td>
                  <td class="r muted">{e.source === "disk" ? t("disk.act.from_disk") : t("disk.act.from_cache")}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </div>
    {:else}
      {#if ended}<div class="muted">{t(ended === "cancelled" ? "disk.act.cancelled" : "disk.act.time_up")}</div>{/if}
      <div class="card banner">
        <div class="text sub">{t("disk.act.basic")}</div>
        <Button kind="primary" onclick={() => (asking = true)}>{t("disk.act.see_all")}</Button>
      </div>
      <div class="card">
        {#if processes === null}
          <p class="muted">{t("disk.act.measuring")}</p>
        {:else if !processes.length}
          <p class="muted">{t("disk.act.quiet")}</p>
        {:else}
          <table class="table">
            <thead><tr><th></th><th>{t("disk.act.who")}</th><th class="r">{t("overview.read")}</th><th class="r">{t("overview.write")}</th></tr></thead>
            <tbody>
              {#each processes as p (p.title)}
                {@const title = p.service ? t(`disk.service.${p.service}`) : p.title}
                <tr>
                  <td class="icon"><span aria-hidden="true">{title.charAt(0).toUpperCase()}</span></td>
                  <td class="name">
                    <button type="button" aria-expanded={open === p.title} onclick={() => (open = open === p.title ? null : p.title)}>
                      <b>{title} {open === p.title ? "▾" : "▸"}</b>
                      <span class="muted">{p.processes > 1 ? t("disk.act.tech_many", { name: p.name, pid: p.pid, n: p.processes }) : t("disk.act.tech", { name: p.name, pid: p.pid })}</span>
                    </button>
                    {#if open === p.title}
                      <div class="open">
                        <div class="eyebrow">{t("disk.act.open_files")}</div>
                        {#each p.files as f (f)}<div class="path" title={f}>{f}</div>{:else}<div class="muted">{t("disk.act.no_files")}</div>{/each}
                      </div>
                    {/if}
                  </td>
                  <td class="r num">{fmt.rate(p.read_bps)}</td>
                  <td class="r num">{fmt.rate(p.write_bps)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </div>
    {/if}
  </div>
</div>

{#if asking}
  <Dialog title={t("disk.act.ask_title")} onclose={() => (asking = false)} width={460}>
    <p class="sub">{t("disk.act.ask_password")}</p>
    <p class="sub">{t("disk.act.ask_scope")}</p>
    <div class="buttons">
      <Button onclick={() => (asking = false)}>{t("disk.cancel")}</Button>
      <Button kind="primary" onclick={start}>{t("disk.act.continue")}</Button>
    </div>
  </Dialog>
{/if}

<style>
  .top { display: grid; grid-template-columns: 180px minmax(0, 1fr); gap: 12px; }
  .now .big { font-size: 24px; }
  .second { margin-top: 12px; }
  .banner { display: flex; align-items: center; gap: 14px; padding: 10px 14px; }
  .banner.on { border-color: var(--bad); }
  .banner i { width: 9px; height: 9px; border-radius: 50%; background: var(--bad); flex: none; }
  .text { flex: 1; }
  p { margin: 0; }
  .icon { width: 40px; vertical-align: top; }
  .icon span { display: grid; place-items: center; width: 28px; height: 28px; border-radius: 7px; font-weight: 700; background: var(--card-2); border: 1px solid var(--line-2); }
  .table td.name { max-width: 0; width: 100%; white-space: normal; }
  .name button { display: block; border: 0; background: transparent; padding: 0; text-align: left; cursor: pointer; }
  .name button span { display: block; font-size: 11px; }
  .open { margin-top: 8px; user-select: text; -webkit-user-select: text; }
  .path { font: 11.5px var(--mono); color: var(--text-2); padding-top: 3px; overflow-wrap: anywhere; }
  .events .who { max-width: 230px; overflow: hidden; text-overflow: ellipsis; }
  .events .file { max-width: 0; width: 100%; overflow: hidden; text-overflow: ellipsis; direction: rtl; text-align: left; font: 11.5px var(--mono); user-select: text; -webkit-user-select: text; }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 16px; }
  p + p { margin-top: 10px; }
</style>
