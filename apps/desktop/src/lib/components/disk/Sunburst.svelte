<script lang="ts">
  import { arcAt, arcMiddle, arcs, RINGS, type Arc } from "../../disk/sunburst.ts";
  import { nodeName } from "../../disk/labels.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { MapNode } from "../../disk/types.ts";
  import MapCanvas, { type Painter } from "./MapCanvas.svelte";

  let { root, color, hovered, onhover, onopen, onmenu, onup }: {
    root: MapNode; color: Map<MapNode, string>; hovered: string; onhover: (path: string) => void;
    onopen: (node: MapNode) => void; onmenu: (node: MapNode, x: number, y: number) => void; onup: () => void;
  } = $props();

  let width = $state(0);
  let height = $state(0);
  const pieces = $derived(arcs(root));
  // The rings are drawn in their own units and scaled to the square the canvas fills.
  const scale = $derived(Math.min(width, height) / RINGS.size || 1);
  let pointed = $state.raw<MapNode | null>(null);
  const centre = $derived(pointed ?? root);
  $effect(() => { root; pointed = null; });

  function point(node: MapNode | null) {
    pointed = node;
    onhover(node?.path ?? "");
  }

  function draw(ctx: CanvasRenderingContext2D, painter: Painter, active: Arc | null) {
    ctx.clearRect(0, 0, width, height);
    ctx.save();
    ctx.scale(scale, scale);
    const middle = RINGS.size / 2;
    const top = -Math.PI / 2;
    const path = (p: Arc) => {
      ctx.beginPath();
      ctx.arc(middle, middle, p.r1, top + p.from, top + p.to);
      ctx.arc(middle, middle, p.r0, top + p.to, top + p.from, true);
      ctx.closePath();
    };
    const gap = painter.color("var(--card)");
    for (const piece of pieces) {
      path(piece);
      ctx.globalAlpha = piece === active ? 1 : [0.95, 0.72, 0.52][piece.level];
      ctx.fillStyle = painter.color(color.get(piece.node) ?? "var(--text-3)");
      ctx.fill();
      ctx.globalAlpha = 1;
      ctx.strokeStyle = gap;
      ctx.lineWidth = 1;
      ctx.stroke();
    }
    if (active) {
      path(active);
      ctx.strokeStyle = painter.color("var(--text)");
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }
    ctx.restore();
  }
</script>

<div class="wrap">
  <MapCanvas label={t("disk.map_label", { name: root.name })} {pieces} {hovered} {draw} bind:width bind:height
    hit={(x, y) => arcAt(pieces, x / scale, y / scale)}
    anchor={(p) => { const m = arcMiddle(p); return { x: m.x * scale, y: m.y * scale }; }}
    onhover={point} {onopen} {onmenu} />
  <button type="button" class="hole" onclick={onup}>
    <span class="mid">{fmt.disk(centre.size)}</span>
    <span class="name">{nodeName(centre)}</span>
    <span class="muted hint">{t("disk.up")}</span>
  </button>
</div>

<style>
  .wrap { container-type: size; position: relative; height: 100%; aspect-ratio: 1; margin: 0 auto; max-width: 100%; }
  .hole { position: absolute; left: 33%; top: 33%; width: 34%; height: 34%; border-radius: 50%; border: 0; background: transparent; cursor: pointer; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; padding: 6px; }
  .name { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-2); font-size: 12px; }
  .hint { font-size: 11px; }
  @container (max-height: 300px) { .hint { display: none; } .mid { font-size: 15px; } .name { font-size: 11px; } }
</style>
