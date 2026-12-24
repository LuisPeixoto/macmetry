<script lang="ts">
  // The installed apps, what each one left, and what opens with the Mac.
  import { onMount } from "svelte";
  import { getBackend, inApp } from "../../api.ts";
  import { daysAgo } from "../../apps.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { nav } from "../../stores/nav.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { Column } from "../../table.ts";
  import type { InstalledApp } from "../../types.ts";
  import Selected from "../apps/Selected.svelte";
  import Startup from "../apps/Startup.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";
  import Card from "../ui/Card.svelte";
  import DataTable from "../ui/DataTable.svelte";

  let apps = $state.raw<InstalledApp[] | null>(null);
  /** By path; absent while still being measured. */
  let sizes = $state.raw<Record<string, number | null>>({});
  let picked = $state<string | null>(null);
  let done = $state("");
  let error = $state("");

  onMount(() => {
    let stopped = false;
    void (async () => {
      try {
        const backend = await getBackend();
        apps = await backend.appsInstalled();
        // In a plain browser `?app=` opens with one chosen, for design work and screenshots.
        if (!inApp) picked = apps.find((a) => a.name === nav.app)?.path ?? null;
        // One at a time: measuring reads every file of the app.
        for (const app of apps) {
          if (stopped) return;
          const size = await backend.appsSize(app.path).catch(() => null);
          sizes = { ...sizes, [app.path]: size };
        }
      } catch (e) { error = String(e); apps ??= []; }
    })();
    return () => { stopped = true; };
  });

  const used = (app: InstalledApp) => {
    const days = daysAgo(app.last_used_ms, Date.now());
    return days === null ? t("apps.never") : days === 0 ? t("apps.today") : days === 1 ? t("apps.yesterday") : t("apps.days", { n: fmt.num(days) });
  };
  const columns = $derived<Column<InstalledApp>[]>([
    { key: "name", label: t("apps.name"), width: 200, grow: true, fixed: true, value: (a) => a.name },
    { key: "size", label: t("apps.size"), width: 100, right: true, value: (a) => sizes[a.path] ?? -1, text: (a) => (a.path in sizes ? (sizes[a.path] == null ? "–" : fmt.disk(sizes[a.path])) : "…") },
    { key: "used", label: t("apps.last_used"), width: 120, value: (a) => a.last_used_ms ?? 0, text: used },
    { key: "type", label: t("apps.type"), width: 110, value: (a) => (a.arch ? t(`apps.arch.${a.arch}`) : "") },
  ]);
  const chosen = $derived(apps?.find((a) => a.path === picked) ?? null);
  function removed(app: InstalledApp) {
    apps = apps?.filter((a) => a.path !== app.path) ?? null;
    picked = null;
    done = t("apps.done", { name: app.name });
  }
</script>

<ViewHeader title={t("nav.apps")} subtitle={t("apps.subtitle")} />

<div class="scroll">
  <div class="stack">
    {#if error}<p class="msg" role="alert">{error}</p>{/if}
    {#if done}<p class="done" role="status">{done}</p>{/if}
    <div class="two">
      <Card title={t("apps.installed")} icon="app">
        {#if apps}
          <div class="list">
            <DataTable id="apps.installed" fill {columns} rows={apps} rowKey={(a) => a.path} sort={{ key: "name", desc: false }} {picked} onpick={(a) => { picked = a.path; done = ""; }} />
          </div>
        {:else}
          <p class="muted" role="status">{t("apps.loading")}</p>
        {/if}
      </Card>
      <Card title={chosen ? t("apps.selected", { name: chosen.name }) : t("apps.bundle")} icon="trash">
        {#if chosen}
          <Selected app={chosen} size={sizes[chosen.path]} onremoved={removed} />
        {:else}
          <p class="muted">{t("apps.pick")}</p>
        {/if}
      </Card>
    </div>
    <Startup />
  </div>
</div>

<style>
  .two { display: grid; grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr); gap: 14px; align-items: start; }
  @media (max-width: 1180px) { .two { grid-template-columns: minmax(0, 1fr); } }
  /* Long enough to browse, short enough to keep the chosen app in sight. */
  .list { height: min(420px, 60vh); }
  .msg { color: var(--bad); margin: 0; }
  .done { color: var(--good); margin: 0; }
</style>
