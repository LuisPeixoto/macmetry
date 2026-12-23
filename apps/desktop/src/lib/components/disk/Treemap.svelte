<script lang="ts">
  import { tiles } from "../../disk/treemap.ts";
  import { nodeName } from "../../disk/labels.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { MapNode } from "../../disk/types.ts";

  let { root, color, hovered, onhover, onopen, onmenu }: {
    root: MapNode; color: Map<MapNode, string>; hovered: string; onhover: (path: string) => void;
    onopen: (node: MapNode) => void; onmenu: (node: MapNode, x: number, y: number) => void;
  } = $props();

  let width = $state(0);
  let height = $state(0);
  const pieces = $derived(tiles(root, width, height));
</script>

<div class="map" role="group" aria-label={t("disk.map_label", { name: root.name })} bind:clientWidth={width} bind:clientHeight={height} onmouseleave={() => onhover("")}>
  {#each pieces as tile, i (tile.node.path || `${tile.level}:${i}`)}
    <button type="button" class:on={!!hovered && tile.node.path === hovered} class:rest={tile.node.kind === "small"}
      style="left:{tile.x}px;top:{tile.y}px;width:{Math.max(0, tile.w - 2)}px;height:{Math.max(0, tile.h - 2)}px;--c:{color.get(tile.node)};--mix:{tile.level ? 46 : 24}%"
      title="{nodeName(tile.node)} · {fmt.disk(tile.node.size)}" aria-label="{nodeName(tile.node)}, {fmt.disk(tile.node.size)}"
      onmouseenter={() => onhover(tile.node.path)} onclick={() => onopen(tile.node)}
      oncontextmenu={(e) => { e.preventDefault(); onmenu(tile.node, e.clientX, e.clientY); }}>
      {#if tile.w > 46 && tile.h > 30}
        <b>{nodeName(tile.node)}</b>
        {#if tile.h > 42}<small>{fmt.disk(tile.node.size)}</small>{/if}
        {#if tile.node.kind === "small" && tile.h > 62 && tile.w > 120}<small>{t("disk.small_open")}</small>{/if}
      {/if}
    </button>
  {/each}
</div>

<style>
  .map { position: relative; width: 100%; height: 100%; overflow: hidden; }
  button { position: absolute; display: flex; flex-direction: column; align-items: flex-start; justify-content: flex-start; overflow: hidden; padding: 4px 6px; border: 1px solid color-mix(in srgb, var(--c) 70%, transparent); border-radius: 7px; background: color-mix(in srgb, var(--c) var(--mix), var(--card)); text-align: left; cursor: pointer; line-height: 1.25; }
  button.on, button:hover { border-color: var(--text); }
  button.rest { border-style: dashed; background: repeating-linear-gradient(45deg, transparent 0 7px, color-mix(in srgb, var(--text-3) 14%, transparent) 7px 9px), var(--card); }
  b, small { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  b { font-size: 12px; }
  small { font-size: 11px; color: var(--text-2); }
</style>
