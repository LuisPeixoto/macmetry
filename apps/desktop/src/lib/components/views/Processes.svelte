<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { duration } from "../../format.ts";
  import { findRow, location, MODES, rowsFor, type Mode, type Row } from "../../processes.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { nav } from "../../stores/nav.svelte.ts";
  import { watchAllProcesses } from "../../stores/processes.ts";
  import { signatures } from "../../stores/signatures.svelte.ts";
  import type { Column } from "../../table.ts";
  import Quit from "../processes/Quit.svelte";
  import AppIcon from "../ui/AppIcon.svelte";
  import Button from "../ui/Button.svelte";
  import Card from "../ui/Card.svelte";
  import DataTable from "../ui/DataTable.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";

  const saved = localStorage.getItem("macmetry.processes.mode") as Mode | null;
  let mode = $state<Mode>(saved && MODES.includes(saved) ? saved : "apps");
  let filter = $state("");
  let picked = $state<string | null>(null);
  /** Rows the person opened in the app list, or closed in the tree. */
  let toggled = $state.raw(new Set<string>());

  onMount(watchAllProcesses);

  const rows = $derived(rowsFor(live.processes, mode));
  const selected = $derived(picked === null ? null : findRow(rows, picked));
  const isOpen = (r: Row) => (mode === "tree") !== toggled.has(r.key);
  // While filtering, everything is searched, open or not.
  const children = (r: Row) => (r.children.length && (filter.trim() || isOpen(r)) ? r.children : null);

  function toggle(r: Row) {
    if (!r.children.length) return;
    const next = new Set(toggled);
    if (!next.delete(r.key)) next.add(r.key);
    toggled = next;
  }

  function setMode(next: Mode) {
    mode = next;
    toggled = new Set();
    picked = null;
    localStorage.setItem("macmetry.processes.mode", next);
  }

  function signer(r: Row): string {
    const s = signatures.get(r.lead.pid, r.lead.name);
    if (!s) return "–";
    return s.kind === "developer" ? s.name : t(`proc.signer.${s.kind}`);
  }
  const kind = (r: Row) => (r.translated === null ? "–" : t(r.translated ? "proc.translated" : "proc.native"));
  const rate = (v: number) => (v > 0 ? fmt.rate(v) : "–");
  const open = (r: Row) => (r.started_ms ? duration(Math.max(0, (live.snapshot?.timestamp_ms ?? 0) - r.started_ms) / 1000) : "–");

  const columns = $derived<Column<Row>[]>([
    { key: "name", label: t("proc.name"), width: 190, grow: true, fixed: true, value: (r) => r.name },
    { key: "cpu", label: t("proc.cpu"), width: 66, right: true, value: (r) => r.cpu_pct, text: (r) => `${fmt.num(r.cpu_pct, 1)}%` },
    { key: "memory", label: t("proc.memory"), width: 84, right: true, value: (r) => r.memory_bytes, text: (r) => fmt.bytes(r.memory_bytes) },
    { key: "peak", label: t("proc.peak"), width: 80, right: true, value: (r) => r.peak_memory_bytes ?? -1, text: (r) => (r.peak_memory_bytes === null ? "–" : fmt.bytes(r.peak_memory_bytes)) },
    { key: "cputime", label: t("proc.cpu_time"), width: 118, right: true, value: (r) => r.cpu_time_ms, text: (r) => duration(r.cpu_time_ms / 1000) },
    { key: "open", label: t("proc.open_for"), width: 96, right: true, value: (r) => (r.started_ms ? -r.started_ms : -Number.MAX_SAFE_INTEGER), text: open },
    { key: "wakeups", label: t("proc.wakeups"), width: 122, right: true, value: (r) => r.wakeups_per_s, text: (r) => fmt.num(r.wakeups_per_s) },
    // Only some Macs count the energy of each process.
    ...(live.processes.some((p) => p.power_w !== null) ? [{ key: "power", label: t("proc.power"), width: 80, right: true, value: (r: Row) => r.power_w ?? -1, text: (r: Row) => (r.power_w === null ? "–" : fmt.watts(r.power_w)) }] : []),
    // Only Apple silicon can run another processor's programs, so elsewhere there is nothing to say.
    ...(live.processes.some((p) => p.translated !== null) ? [{ key: "type", label: t("proc.type"), width: 70, value: kind }] : []),
    { key: "signature", label: t("proc.signature"), width: 130, value: signer },
    { key: "pid", label: t("proc.pid"), width: 70, right: true, value: (r) => r.lead.pid },
    { key: "user", label: t("proc.user"), width: 100, value: (r) => r.lead.user },
    { key: "threads", label: t("proc.threads"), width: 76, right: true, value: (r) => r.threads },
    { key: "read", label: t("proc.read"), width: 96, right: true, value: (r) => r.disk_read_bps, text: (r) => rate(r.disk_read_bps) },
    { key: "write", label: t("proc.write"), width: 96, right: true, value: (r) => r.disk_write_bps, text: (r) => rate(r.disk_write_bps) },
  ]);

  const parent = $derived(selected ? live.processes.find((p) => p.pid === selected.lead.ppid) : undefined);
  const facts = $derived.by<[string, string][]>(() => {
    if (!selected) return [];
    const p = selected.lead;
    const disk = [
      selected.disk_read_bps > 0 ? t("proc.reading", { rate: fmt.rate(selected.disk_read_bps) }) : "",
      selected.disk_write_bps > 0 ? t("proc.writing", { rate: fmt.rate(selected.disk_write_bps) }) : "",
    ].filter(Boolean).join(" · ");
    return [
      [t("proc.path"), p.path ? (selected.group ? location(p.path) : p.path) : "–"],
      [t("proc.parent"), p.ppid > 0 ? `${parent?.name ?? (p.ppid === 1 ? "launchd" : "–")} (PID ${p.ppid})` : "–"],
      [selected.group ? t("proc.in_group") : t("proc.pid"), String(selected.group ? selected.count : p.pid)],
      [t("proc.user"), p.user],
      [t("proc.signature"), signer(selected)],
      [t("proc.disk_now"), disk || t("proc.disk_idle")],
    ];
  });

  /** Every process of the row: a group's children, or in the tree only the row itself. */
  const chosen = $derived(selected ? (selected.group ? selected.children.map((c) => c.lead.pid) : [selected.lead.pid]) : []);

  $effect(() => {
    if (selected) signatures.want(selected.lead.pid, selected.lead.name);
  });

  /** The row each name cell shows, for the observer below. */
  const shown = new WeakMap<Element, Row>();
  const onScreen = new IntersectionObserver((entries) => {
    for (const e of entries) {
      const r = e.isIntersecting ? shown.get(e.target) : undefined;
      if (r) signatures.want(r.lead.pid, r.lead.name);
    }
  });
  onDestroy(() => onScreen.disconnect());

  /** Asks for the signature of a row once it is on screen: checking every process would take a while and be wasted. */
  function want(node: Element, r: Row) {
    shown.set(node, r);
    onScreen.observe(node);
    return {
      update(next: Row) {
        const changed = shown.get(node)?.lead.pid !== next.lead.pid;
        shown.set(node, next);
        // Observing again reports whether the cell is on screen now.
        if (changed) { onScreen.unobserve(node); onScreen.observe(node); }
      },
      destroy: () => onScreen.unobserve(node),
    };
  }
</script>

<ViewHeader title={t("nav.processes")} subtitle={t("proc.subtitle", { n: live.processes.length })}>
  {#snippet actions()}
    <select aria-label={t("proc.view_as")} value={mode} onchange={(e) => setMode(e.currentTarget.value as Mode)}>
      {#each MODES as m (m)}<option value={m}>{t(`proc.mode.${m}`)}</option>{/each}
    </select>
  {/snippet}
</ViewHeader>

<div class="scroll">
  {#if !live.processes.length}
    <EmptyState icon="processes" title={t("proc.waiting")} />
  {:else}
    <Card>
      <div class="list" class:short={selected}>
        <DataTable id="processes" {columns} {rows} rowKey={(r) => r.key} sort={{ key: "cpu", desc: true }} fill bind:filter
          hidden={["pid", "user", "threads", "read", "write"]} {picked} onpick={(r) => (picked = String(r.key))} {isOpen} {toggle} {children}>
          {#snippet cell(r: Row, c: Column<Row>, depth: number)}
            {#if c.key === "name"}
              <span class="name" style="padding-left:{depth * 18}px" use:want={r}>
                {#if r.children.length}
                  <button type="button" class="twist" aria-expanded={isOpen(r)} aria-label={t("proc.show_inside", { name: r.name })}
                    onclick={(e) => { e.stopPropagation(); toggle(r); }}>{isOpen(r) ? "▾" : "▸"}</button>
                {:else}<span class="twist"></span>{/if}
                <AppIcon pid={r.lead.pid} name={r.lead.name} />{r.name}{#if r.group}<span class="muted"> · {r.count}</span>{/if}
              </span>
            {:else}
              {c.text ? c.text(r) : c.value(r)}
            {/if}
          {/snippet}
        </DataTable>
      </div>
    </Card>
    {#if selected}
      <Card title={t("proc.selected", { name: selected.name })}>
        <dl>
          {#each facts as [label, value] (label)}<div><dt class="muted">{label}</dt><dd title={value}>{value}</dd></div>{/each}
        </dl>
        {#if selected.lead.app}<div class="open"><Button kind="primary" onclick={() => nav.openApp(selected!.lead.app!)}>{t("app.open")}</Button></div>{/if}
        {#key selected.key}<Quit pids={chosen} name={selected.name} app={selected.group || !!selected.lead.app} />{/key}
      </Card>
    {/if}
    <p class="note muted">{t("proc.note")}</p>
  {/if}
</div>

<style>
  .list { height: max(320px, calc(100vh - 210px)); }
  .list.short { height: max(300px, calc(100vh - 400px)); }
  .name { display: inline-flex; align-items: center; max-width: 100%; }
  .twist { display: inline-block; width: 18px; flex: none; border: 0; background: transparent; padding: 0; color: var(--text-3); cursor: pointer; }
  select { height: 30px; border-radius: 9px; border: 1px solid var(--line-2); background: var(--card-2); color: var(--text); font: inherit; padding: 0 8px; }
  dl { margin: 0; }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 5px 0; border-top: 1px solid var(--line); font-size: 12.5px; }
  dd { margin: 0; text-align: right; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; }
  dl { margin-bottom: 10px; }
  .open { margin-bottom: 8px; }
  .note { font-size: 12px; margin: 0 4px; }
</style>
