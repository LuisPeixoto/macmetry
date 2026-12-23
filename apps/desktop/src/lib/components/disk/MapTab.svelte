<script lang="ts">
  import { actionsFor } from "../../disk/actions.ts";
  import { getDisk } from "../../disk/api.ts";
  import { CATEGORY_COLOR, LEGEND } from "../../disk/colors.ts";
  import { colors, nodeName } from "../../disk/labels.ts";
  import { diskStore as store } from "../../stores/disk.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { Entry, MapNode } from "../../disk/types.ts";
  import Button from "../ui/Button.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import EntryList from "./EntryList.svelte";
  import Sunburst from "./Sunburst.svelte";
  import TreeList from "./TreeList.svelte";
  import Treemap from "./Treemap.svelte";

  const status = $derived(store.status);
  const folder = $derived(store.folder);
  const result = $derived(status?.result ?? null);
  const scanning = $derived(status?.running ?? false);

  let hovered = $state("");
  let search = $state("");
  let hits = $state.raw<Entry[] | null>(null);
  let menu = $state.raw<{ x: number; y: number; path: string; name: string; id: number | null; size: number } | null>(null);
  let chosen = $state("/");

  const color = $derived(folder ? colors(folder.map, store.colorMode) : new Map<MapNode, string>());
  // The list and the tree take the colour each thing has on the map.
  const byPath = $derived(new Map((folder?.map.children ?? []).map((n) => [n.path, color.get(n) ?? "var(--text-3)"])));
  const colorOf = (e: Entry) => (store.colorMode === "kind" ? CATEGORY_COLOR[e.category] : (byPath.get(e.path) ?? "var(--text-3)"));

  let split = $state<HTMLDivElement>();
  function dragSplit(event: PointerEvent) {
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    const move = (e: PointerEvent) => store.setListWidth(split!.getBoundingClientRect().right - e.clientX);
    handle.addEventListener("pointermove", move);
    handle.addEventListener("lostpointercapture", () => handle.removeEventListener("pointermove", move), { once: true });
    event.preventDefault();
  }
  function splitKeys(event: KeyboardEvent) {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    store.setListWidth(store.listWidth + (event.key === "ArrowLeft" ? 24 : -24));
  }

  const hover = $derived.by(() => {
    const find = (node: MapNode): MapNode | null => (node.path === hovered ? node : node.children.reduce<MapNode | null>((found, c) => found ?? find(c), null));
    return hovered && folder ? find(folder.map) : null;
  });
  const places = $derived.by(() => {
    const volumes = live.snapshot?.disks?.volumes ?? [];
    const list = volumes.map((v) => ({ path: v.mount_point, name: v.name }));
    if (!list.some((p) => p.path === "/")) list.unshift({ path: "/", name: "Macintosh HD" });
    const root = status?.root || chosen;
    if (root && !list.some((p) => p.path === root)) list.push({ path: root, name: root });
    return list;
  });
  $effect(() => { if (status?.root) chosen = status.root; });

  async function pick(value: string) {
    if (value !== "…") { chosen = value; return void store.scan(value); }
    const path = await (await getDisk()).chooseFolder();
    if (path) { chosen = path; void store.scan(path); }
  }

  let asked = 0;
  async function find(text: string) {
    search = text;
    const mine = ++asked;
    if (text.trim().length < 2) { hits = null; return; }
    const found = await (await getDisk()).search(text);
    if (mine === asked) hits = found;
  }

  async function choose(hit: Entry) {
    hits = null;
    search = "";
    await store.show(hit.path);
    hovered = hit.path;
  }

  function openNode(node: MapNode) {
    // The merged smaller items open their folder with every one of them listed.
    if (node.id !== null) void store.open(node.id, node.kind === "small");
  }
  const nodeMenu = (node: MapNode, x: number, y: number) => { if (node.path) menu = { x, y, path: node.path, name: node.name, id: node.id, size: node.size }; };
  const entryMenu = (e: Entry, x: number, y: number) => { if (e.path) menu = { x, y, path: e.path, name: e.name, id: e.id, size: e.size }; };

  const actions = $derived(menu ? actionsFor(menu) : []);

  function keys(e: KeyboardEvent) {
    const typing = (e.target as HTMLElement | null)?.closest("input, select, [role=menu], [role=dialog]");
    if (!typing && (e.key === "Backspace" || (e.metaKey && e.key === "ArrowUp"))) { e.preventDefault(); store.up(); }
  }

  const ago = (ms: number) => fmt.duration(Math.max(0, (Date.now() - ms) / 1000));
</script>

<svelte:window onkeydown={keys} />

<div class="tab">
  <div class="bar">
    <select aria-label={t("disk.what_to_scan")} value={chosen} onchange={(e) => pick(e.currentTarget.value)} disabled={scanning}>
      {#each places as p (p.path)}<option value={p.path}>{p.name}</option>{/each}
      <option value="…">{t("disk.choose_folder")}</option>
    </select>
    {#if folder && !scanning}
      <nav aria-label={t("disk.path")}>
        {#each folder.crumbs as c, i (c.id)}
          {#if i}<span class="muted">›</span>{/if}
          <button type="button" aria-current={i === folder.crumbs.length - 1 ? "location" : undefined} onclick={() => store.open(c.id)}>{c.name}</button>
        {/each}
      </nav>
      <div class="search">
        <input type="search" placeholder={t("disk.search")} aria-label={t("disk.search")} value={search} oninput={(e) => find(e.currentTarget.value)}
          onkeydown={(e) => { if (e.key === "Escape") { hits = null; search = ""; } }} />
        {#if hits}
          <div class="hits card">
            {#each hits.slice(0, 30) as h (h.path)}
              <button type="button" onclick={() => choose(h)}><span class="ell">{h.path}</span><span class="num muted">{fmt.disk(h.size)}</span></button>
            {:else}
              <p class="muted">{t("disk.no_results")}</p>
            {/each}
          </div>
        {/if}
      </div>
      <Segmented label={t("disk.style")} value={store.style} onchange={(v) => store.setStyle(v)}
        options={[{ value: "sun", label: t("disk.style.sun") }, { value: "blocks", label: t("disk.style.blocks") }, { value: "tree", label: t("disk.style.tree") }]} />
      <Button onclick={() => store.scan(chosen)}>{t("disk.rescan")}</Button>
    {/if}
  </div>

  {#if scanning && status}
    <div class="card center" role="status">
      <div class="big">{t("disk.scanning_items", { n: fmt.num(status.items) })}</div>
      <div class="sub num">{t("disk.scanning_sub", { size: fmt.disk(status.bytes), time: fmt.duration(status.seconds) })}</div>
      <div class="muted path">{status.current}</div>
      <Button onclick={() => store.cancel()}>{t("disk.cancel")}</Button>
      <div class="muted small">{t("disk.scanning_note")}</div>
    </div>
  {:else if folder && result}
    {#if result.denied > 0}
      <div class="card note"><b class="warn">!</b><span>{t("disk.no_access", { n: fmt.num(result.denied) })}</span><Button onclick={async () => (await getDisk()).openFullAccess()}>{t("disk.open_settings")}</Button></div>
    {/if}
    {#if result.shared > 0}<div class="muted small">{t("disk.shared", { size: fmt.disk(result.shared) })}</div>{/if}
    <div class="split" bind:this={split} style="--list:{store.listWidth}px">
      <section class="card map">
        <div class="draw">
          {#if store.style === "sun"}
            <Sunburst root={folder.map} {color} {hovered} onhover={(p) => (hovered = p)} onopen={openNode} onmenu={nodeMenu} onup={() => store.up()} />
          {:else if store.style === "blocks"}
            <Treemap root={folder.map} {color} {hovered} onhover={(p) => (hovered = p)} onopen={openNode} onmenu={nodeMenu} />
          {:else}
            <TreeList {folder} {colorOf} />
          {/if}
        </div>
        <footer>
          {#if store.style !== "tree"}
            <span class="muted">{t("disk.color_by")}</span>
            <Segmented label={t("disk.color_by")} value={store.colorMode} onchange={(v) => store.setColorMode(v)}
              options={[{ value: "folder", label: t("disk.color.folder") }, { value: "kind", label: t("disk.color.kind") }]} />
          {/if}
          {#if store.colorMode === "kind" && store.style !== "tree"}
            {#each LEGEND as c (c)}<span class="key"><i style="background:{CATEGORY_COLOR[c]}"></i>{t(`disk.cat.${c}`)}</span>{/each}
          {/if}
          {#if hover}<span class="hover"><b>{nodeName(hover)}</b> · {fmt.disk(hover.size)} · {fmt.percent(folder.size ? (hover.size / folder.size) * 100 : 0, 1)}</span>{/if}
          <span class="muted total">{t("disk.scanned", { size: fmt.disk(result.total), n: fmt.num(result.items), time: ago(result.scanned_at_ms) })}</span>
        </footer>
      </section>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div class="divider" role="separator" aria-orientation="vertical" aria-label={t("disk.resize_list")} aria-valuenow={store.listWidth} tabindex="0" onpointerdown={dragSplit} onkeydown={splitKeys}></div>
      <EntryList {folder} {hovered} {colorOf} onhover={(p) => (hovered = p)} onopen={(id) => store.open(id)} onmenu={entryMenu} />
    </div>
  {:else}
    <div class="card center">
      <div class="mid">{t("disk.scan_title")}</div>
      <p class="sub">{t("disk.scan_text")}</p>
      <Button kind="primary" onclick={() => store.scan(chosen)}>{t("disk.scan")}</Button>
    </div>
  {/if}
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} title={nodeName({ kind: "folder", name: menu.name })} items={actions} onclose={() => (menu = null)} />
{/if}

<style>
  .tab { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: 10px; padding: 0 28px 16px; }
  .bar { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  select, input { height: 30px; border-radius: 9px; border: 1px solid var(--line-2); background: var(--card-2); color: var(--text); font: inherit; padding: 0 10px; max-width: 210px; }
  nav { display: flex; align-items: center; gap: 4px; flex: 1; min-width: 160px; overflow-x: auto; white-space: nowrap; }
  nav button { border: 0; background: transparent; padding: 2px 3px; cursor: pointer; color: var(--text-2); }
  nav button[aria-current] { color: var(--text); font-weight: 600; }
  .search { position: relative; }
  input { width: 170px; }
  .hits { position: absolute; right: 0; top: 34px; z-index: 10; width: 440px; max-height: 320px; overflow-y: auto; padding: 6px; }
  .hits button { display: flex; justify-content: space-between; gap: 10px; width: 100%; border: 0; background: transparent; padding: 6px 8px; border-radius: 7px; text-align: left; cursor: pointer; }
  .hits button:hover, .hits button:focus-visible { background: var(--card-2); }
  .hits .ell { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; min-width: 0; }
  .hits p { margin: 6px 8px; }
  .center { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; text-align: center; }
  .center p { max-width: 440px; margin: 0; }
  .path { max-width: 80%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-height: 1.45em; }
  .small { font-size: 12px; }
  .note { display: flex; align-items: center; gap: 12px; padding: 9px 14px; }
  .note span { flex: 1; }
  .warn { color: var(--warn); }
  .split { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) 12px min(var(--list), 46%); }
  .divider { cursor: col-resize; touch-action: none; margin: 0 3px; border-radius: 3px; }
  .divider:hover, .divider:focus-visible { background: var(--accent); }
  .hover { color: var(--text); max-width: 46ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .map { display: flex; flex-direction: column; min-height: 0; padding: 10px; gap: 8px; }
  .draw { flex: 1; min-height: 0; }
  footer { display: flex; align-items: center; flex-wrap: wrap; gap: 6px 12px; font-size: 11.5px; color: var(--text-2); }
  .key { display: inline-flex; align-items: center; gap: 5px; }
  .key i { width: 9px; height: 9px; border-radius: 3px; }
  .total { margin-left: auto; }
</style>
