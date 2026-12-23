<script lang="ts">
  import { arcs, RINGS } from "../../disk/sunburst.ts";
  import { nodeName } from "../../disk/labels.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { MapNode } from "../../disk/types.ts";

  let { root, color, hovered, onhover, onopen, onmenu, onup }: {
    root: MapNode; color: Map<MapNode, string>; hovered: string; onhover: (path: string) => void;
    onopen: (node: MapNode) => void; onmenu: (node: MapNode, x: number, y: number) => void; onup: () => void;
  } = $props();

  const pieces = $derived(arcs(root));
  let pointed = $state.raw<MapNode | null>(null);
  const centre = $derived(pointed ?? root);

  function point(node: MapNode | null) {
    pointed = node;
    onhover(node?.path ?? "");
  }
</script>

<div class="wrap">
  <!-- The list beside the map says the same things and is reachable by keyboard, so the arcs are for the pointer. -->
  <svg viewBox="0 0 {RINGS.size} {RINGS.size}" role="img" aria-label={t("disk.map_label", { name: root.name })} onmouseleave={() => point(null)}>
    {#each pieces as piece, i (piece.node.path || `${piece.level}:${i}`)}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <path d={piece.d} fill={color.get(piece.node)} opacity={hovered && piece.node.path === hovered ? 1 : [0.95, 0.72, 0.52][piece.level]}
        class:open={piece.node.id !== null}
        onmouseenter={() => point(piece.node)} onclick={() => onopen(piece.node)}
        oncontextmenu={(e) => { e.preventDefault(); onmenu(piece.node, e.clientX, e.clientY); }}>
        <title>{nodeName(piece.node)} · {fmt.disk(piece.node.size)}</title>
      </path>
    {/each}
  </svg>
  <button type="button" class="hole" onclick={onup}>
    <span class="mid">{fmt.disk(centre.size)}</span>
    <span class="name">{nodeName(centre)}</span>
    <span class="muted hint">{t("disk.up")}</span>
  </button>
</div>

<style>
  .wrap { container-type: size; position: relative; height: 100%; aspect-ratio: 1; margin: 0 auto; max-width: 100%; }
  svg { width: 100%; height: 100%; display: block; }
  path { stroke: var(--card); stroke-width: 1; }
  path.open { cursor: pointer; }
  path:hover { opacity: 1; }
  .hole { position: absolute; left: 33%; top: 33%; width: 34%; height: 34%; border-radius: 50%; border: 0; background: transparent; cursor: pointer; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; padding: 6px; }
  .name { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-2); font-size: 12px; }
  .hint { font-size: 11px; }
  @container (max-height: 300px) { .hint { display: none; } .mid { font-size: 15px; } .name { font-size: 11px; } }
</style>
