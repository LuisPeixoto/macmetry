<script lang="ts">
  import { tileAt, tiles, type Tile } from "../../disk/treemap.ts";
  import { nodeName } from "../../disk/labels.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { MapNode } from "../../disk/types.ts";
  import MapCanvas, { type Painter } from "./MapCanvas.svelte";

  let { root, color, hovered, onhover, onopen, onmenu }: {
    root: MapNode; color: Map<MapNode, string>; hovered: string; onhover: (path: string) => void;
    onopen: (node: MapNode) => void; onmenu: (node: MapNode, x: number, y: number) => void;
  } = $props();

  let width = $state(0);
  let height = $state(0);
  const pieces = $derived(tiles(root, width, height));

  /** The text, cut with an ellipsis to fit. */
  function fit(ctx: CanvasRenderingContext2D, text: string, room: number): string {
    if (ctx.measureText(text).width <= room) return text;
    let low = 0, high = text.length;
    while (low < high) {
      const middle = Math.ceil((low + high) / 2);
      if (ctx.measureText(`${text.slice(0, middle)}…`).width <= room) low = middle;
      else high = middle - 1;
    }
    return `${text.slice(0, low)}…`;
  }

  function draw(ctx: CanvasRenderingContext2D, painter: Painter, active: Tile | null) {
    ctx.clearRect(0, 0, width, height);
    const [card, ink, soft, faint] = ["--card", "--text", "--text-2", "--text-3"].map((v) => painter.color(`var(${v})`));
    for (const tile of pieces) {
      const w = tile.w - 2, h = tile.h - 2;
      if (w <= 0 || h <= 0) continue;
      const own = painter.color(color.get(tile.node) ?? "var(--text-3)");
      ctx.beginPath();
      ctx.roundRect(tile.x + 0.5, tile.y + 0.5, Math.max(0, w - 1), Math.max(0, h - 1), 7);
      ctx.globalAlpha = 1;
      ctx.fillStyle = card;
      ctx.fill();
      const rest = tile.node.kind === "small";
      ctx.globalAlpha = rest ? 0.08 : tile.level ? 0.46 : 0.24;
      ctx.fillStyle = rest ? faint : own;
      ctx.fill();
      ctx.globalAlpha = tile === active ? 1 : 0.7;
      ctx.strokeStyle = tile === active ? ink : own;
      ctx.lineWidth = tile === active ? 2 : 1;
      // The merged smaller items are set apart by a dashed edge, not only by their colour.
      ctx.setLineDash(rest ? [4, 3] : []);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.globalAlpha = 1;
      if (tile.w <= 46 || tile.h <= 30) continue;
      const x = tile.x + 6, room = w - 12;
      ctx.textBaseline = "top";
      ctx.fillStyle = ink;
      ctx.font = `700 12px ${painter.font}`;
      ctx.fillText(fit(ctx, nodeName(tile.node), room), x, tile.y + 5);
      ctx.fillStyle = soft;
      ctx.font = `11px ${painter.font}`;
      if (tile.h > 42) ctx.fillText(fit(ctx, fmt.disk(tile.node.size), room), x, tile.y + 20);
      if (rest && tile.h > 62 && tile.w > 120) ctx.fillText(fit(ctx, t("disk.small_open"), room), x, tile.y + 34);
    }
  }
</script>

<MapCanvas label={t("disk.map_label", { name: root.name })} {pieces} {hovered} {draw} bind:width bind:height
  hit={(x, y) => tileAt(pieces, x, y)} anchor={(p) => ({ x: p.x + p.w / 2, y: p.y + p.h / 2 })}
  onhover={(node) => onhover(node?.path ?? "")} {onopen} {onmenu} />
