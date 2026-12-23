<script lang="ts">
  import { getDisk } from "../../disk/api.ts";
  import { LEGEND } from "../../disk/colors.ts";
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { Category, FileHit } from "../../disk/types.ts";
  import Segmented from "../ui/Segmented.svelte";
  import Select from "../ui/Select.svelte";
  import Duplicates from "./Duplicates.svelte";
  import FilePath from "./FilePath.svelte";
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
          options={[1, 100, 500, 1000, 5000].map((mb) => ({ value: mb, label: t("disk.files.over", { size: fmt.disk(mb * 1e6) }) }))} />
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
        <table class="table">
          <thead><tr><th>{t("disk.files.file")}</th><th class="r">{t("disk.col.size")}</th><th class="r">{t("disk.col.changed")}</th><th></th></tr></thead>
          <tbody>
            {#each hits as f (f.path)}
              <tr>
                <td class="name"><FilePath path={f.path} note={f.cloned ? t("disk.note.cloned") : ""} /></td>
                <td class="r num">{fmt.disk(f.size)}</td>
                <td class="r num muted">{new Date(f.modified * 1000).toLocaleDateString()}</td>
                <td class="r"><MarkButton path={f.path} size={f.size} /></td>
              </tr>
            {:else}
              <tr><td colspan="4" class="muted">{t("disk.files.none")}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </div>
</div>

<style>
  .filters { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
  .table td.name { max-width: 0; width: 100%; }
  p { margin: 0 0 10px; }
</style>
