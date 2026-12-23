<script lang="ts">
  import { getDisk } from "../../disk/api.ts";
  import { CATEGORY_COLOR, LEGEND } from "../../disk/colors.ts";
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { Column } from "../../table.ts";
  import type { Category, FileHit } from "../../disk/types.ts";
  import DataTable from "../ui/DataTable.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import Select from "../ui/Select.svelte";
  import Duplicates from "./Duplicates.svelte";
  import MarkButton from "./MarkButton.svelte";

  let mode = $state<"large" | "old" | "dup">("large");
  let category = $state<"all" | Category>("all");
  let minMb = $state(100);
  let days = $state(365);
  let hits = $state.raw<FileHit[] | null>(null);

  // Reads again when a filter changes, and when the scan changes (a new one, or a removal).
  $effect(() => {
    const filter = { category: category === "all" ? null : category, min_size: minMb * 1e6, older_than_days: mode === "old" ? days : null };
    if (mode === "dup" || !store.status?.result) return;
    let stale = false;
    void (async () => {
      try {
        const found = await (await getDisk()).files(filter);
        if (!stale) hits = found;
      } catch (e) { store.error = String(e); }
    })();
    return () => { stale = true; };
  });

  const name = (f: FileHit) => f.path.slice(f.path.lastIndexOf("/") + 1);
  const columns = $derived<Column<FileHit>[]>([
    { key: "name", label: t("disk.col.name"), width: 200, fixed: true, value: name },
    { key: "folder", label: t("disk.col.folder"), width: 200, grow: true, value: (f) => f.path.slice(0, f.path.lastIndexOf("/")) || "/" },
    { key: "kind", label: t("disk.color.kind"), width: 100, value: (f) => t(`disk.cat.${f.category === "system" ? "other" : f.category}`) },
    { key: "size", label: t("disk.col.size"), width: 90, right: true, value: (f) => f.size, text: (f) => fmt.disk(f.size) },
    { key: "changed", label: t("disk.col.changed"), width: 100, right: true, value: (f) => f.modified, text: (f) => new Date(f.modified * 1000).toLocaleDateString() },
  ]);
</script>

<div class="scroll">
  <div class="stack">
    <div class="filters">
      <Segmented label={t("disk.files.what")} value={mode} onchange={(v) => (mode = v)}
        options={[{ value: "large", label: t("disk.files.large") }, { value: "old", label: t("disk.files.old") }, { value: "dup", label: t("disk.files.dup") }]} />
      {#if mode !== "dup"}
        <Select label={t("disk.files.kind")} value={category} onchange={(v) => (category = v)}
          options={[{ value: "all", label: t("disk.files.all_kinds") }, ...LEGEND.map((c) => ({ value: c, label: t(`disk.cat.${c}`) }))]} />
        <Select label={t("disk.files.min")} value={minMb} onchange={(v) => (minMb = v)}
          options={[1, 10, 100, 500, 1000, 5000].map((mb) => ({ value: mb, label: t("disk.files.over", { size: fmt.disk(mb * 1e6) }) }))} />
      {/if}
      {#if mode === "old"}
        <Select label={t("disk.files.age")} value={days} onchange={(v) => (days = v)}
          options={[{ value: 180, label: t("disk.files.six_months") }, { value: 365, label: t("disk.files.one_year") }, { value: 730, label: t("disk.files.two_years") }]} />
      {/if}
    </div>

    {#if mode === "dup"}
      <Duplicates />
    {:else if hits}
      <div class="card">
        {#if mode === "old"}<p class="muted">{t("disk.files.old_note")}</p>{/if}
        <DataTable id="files" {columns} rows={hits} rowKey={(f) => f.path} sort={{ key: "size", desc: true }} empty={t("disk.files.none")}
          item={(f) => ({ path: f.path, size: f.size, name: name(f) })} onopen={(f) => store.show(f.path)} trailingWidth={110}>
          {#snippet cell(f, c)}
            {#if c.key === "name"}
              <i class="dot" style="background:{CATEGORY_COLOR[f.category]}"></i><b>{name(f)}</b>{#if f.cloned}<span class="muted" title={t("disk.note.cloned")}> ⧉</span>{/if}
            {:else}
              {c.text ? c.text(f) : c.value(f)}
            {/if}
          {/snippet}
          {#snippet trailing(f)}<MarkButton path={f.path} size={f.size} />{/snippet}
        </DataTable>
      </div>
    {/if}
  </div>
</div>

<style>
  .filters { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
  .dot { display: inline-block; width: 9px; height: 9px; border-radius: 3px; margin-right: 7px; }
  p { margin: 0 0 10px; }
</style>
