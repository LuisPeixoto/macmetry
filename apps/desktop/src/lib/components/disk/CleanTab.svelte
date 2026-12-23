<script lang="ts">
  import { getDisk } from "../../disk/api.ts";
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { Suggestion } from "../../disk/types.ts";
  import FilePath from "./FilePath.svelte";
  import MarkButton from "./MarkButton.svelte";
  import Select from "../ui/Select.svelte";

  let found = $state.raw<Suggestion[] | null>(null);
  let open = $state<string | null>(null);

  $effect(() => {
    if (!store.status?.result) return;
    let stale = false;
    void (async () => {
      try {
        const next = await (await getDisk()).cleanup();
        if (!stale) found = next;
      } catch (e) { store.error = String(e); }
    })();
    return () => { stale = true; };
  });

  let order = $state<"size" | "name" | "safe">("size");
  const listed = $derived([...(found ?? [])].sort((a, b) =>
    order === "name" ? t(`disk.rule.${a.rule}.title`).localeCompare(t(`disk.rule.${b.rule}.title`))
    : order === "safe" ? Number(b.safe) - Number(a.safe) || b.size - a.size
    : b.size - a.size));
  const total = $derived((found ?? []).reduce((a, s) => a + s.size, 0));
  const all = (s: Suggestion) => s.items.every((i) => store.isMarked(i.path));

  /** Marks or unmarks every item of a suggestion. */
  function pick(s: Suggestion) {
    const add = !all(s);
    for (const item of s.items) {
      if (store.isMarked(item.path) !== add) store.toggle({ path: item.path, size: item.size, name: item.path.slice(item.path.lastIndexOf("/") + 1) });
    }
  }
</script>

<div class="scroll">
  <div class="stack">
    {#if found}
      <div class="muted">{t(found.length ? "disk.clean.summary" : "disk.clean.none", { size: fmt.disk(total) })}</div>
      {#if found.length}
        <div class="card">
          <div class="order">
            <Select label={t("table.sort_by")} value={order} onchange={(v) => (order = v)}
              options={[{ value: "size", label: t("disk.col.size") }, { value: "name", label: t("disk.col.name") }, { value: "safe", label: t("disk.clean.by_safe") }]} />
          </div>
          {#each listed as s (s.rule)}
            <div class="rule">
              <input type="checkbox" checked={all(s)} onchange={() => pick(s)} aria-label={t(`disk.rule.${s.rule}.title`)} />
              <div class="text">
                <b>{t(`disk.rule.${s.rule}.title`)}</b>
                <div class="sub">{t(`disk.rule.${s.rule}.what`)}</div>
                <div class="muted small">{t("disk.clean.back", { how: t(`disk.rule.${s.rule}.back`) })}</div>
                <button type="button" class="more" aria-expanded={open === s.rule} onclick={() => (open = open === s.rule ? null : s.rule)}>{t(s.items.length === 1 ? "disk.clean.item" : "disk.clean.items", { n: s.items.length })} {open === s.rule ? "▾" : "▸"}</button>
              </div>
              <span class="pill" class:good={s.safe} class:warn={!s.safe}>{s.safe ? t("disk.clean.safe") : t("disk.clean.check")}</span>
              <b class="num size">{fmt.disk(s.size)}</b>
            </div>
            {#if open === s.rule}
              <ul>
                {#each s.items.slice(0, 200) as item (item.path)}
                  <li><div class="where"><FilePath path={item.path} /></div><span class="num">{fmt.disk(item.size)}</span><MarkButton path={item.path} size={item.size} /></li>
                {/each}
              </ul>
            {/if}
          {/each}
        </div>
      {/if}
    {/if}
  </div>
</div>

<style>
  .rule { display: grid; grid-template-columns: 20px minmax(0, 1fr) auto 80px; gap: 12px; align-items: center; padding: 12px 0; border-top: 1px solid var(--line); }
  .order { display: flex; justify-content: flex-end; }
  input { width: 16px; height: 16px; accent-color: var(--accent); cursor: pointer; }
  .small { font-size: 11.5px; }
  .size { text-align: right; }
  .more { border: 0; background: transparent; padding: 0; margin-top: 2px; font-size: 11.5px; color: var(--accent); cursor: pointer; }
  ul { list-style: none; margin: 0; padding: 0 0 8px 32px; }
  li { display: flex; align-items: center; gap: 10px; padding: 6px 0; border-top: 1px solid var(--line); }
  .where { flex: 1; min-width: 0; }
</style>
