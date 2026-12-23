<script lang="ts" module>
  export interface Painter {
    /** A CSS colour, including `var(--x)`, as the canvas understands it in the current theme. */
    color: (css: string) => string;
    font: string;
  }
</script>

<script lang="ts" generics="P extends { node: MapNode }">
  // What the two maps share: a sharp canvas that follows its size and the theme, the pointer, the keyboard and the
  // tooltip. A canvas has no elements inside it, so the piece reached by keyboard is announced and outlined here.
  import { nodeName } from "../../disk/labels.ts";
  import type { MapNode } from "../../disk/types.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";

  let { label, pieces, hit, anchor, draw, hovered, onhover, onopen, onmenu, width = $bindable(0), height = $bindable(0) }: {
    label: string; pieces: P[]; hovered: string;
    /** The piece at a point of the canvas, or -1. */
    hit: (x: number, y: number) => number;
    anchor: (piece: P) => { x: number; y: number };
    draw: (ctx: CanvasRenderingContext2D, painter: Painter, active: P | null) => void;
    onhover: (node: MapNode | null) => void; onopen: (node: MapNode) => void; onmenu: (node: MapNode, x: number, y: number) => void;
    width?: number; height?: number;
  } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let pointer = $state.raw<{ index: number; x: number; y: number } | null>(null);
  let keyed = $state(-1);
  let focused = $state(false);
  let theme = $state(0);

  // Another folder, or another size, gives other pieces: what was pointed at is gone.
  $effect(() => { pieces; pointer = null; keyed = -1; });

  $effect(() => {
    const watcher = new MutationObserver(() => theme++);
    watcher.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => watcher.disconnect();
  });

  const current = $derived(focused && keyed >= 0 ? keyed : (pointer?.index ?? -1));
  // The list beside the map can point at a piece too.
  const active = $derived(pieces[current] ?? (hovered ? (pieces.find((p) => p.node.path === hovered) ?? null) : null));
  const tip = $derived.by(() => {
    const piece = pieces[current];
    if (!piece) return null;
    const at = focused && keyed >= 0 ? anchor(piece) : pointer!;
    return { node: piece.node, x: Math.max(0, Math.min(at.x + 12, width - 190)), y: Math.max(0, Math.min(at.y + 14, height - 44)) };
  });

  $effect(() => {
    if (!canvas || !width || !height) return;
    theme;
    const scale = window.devicePixelRatio || 1;
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    const style = getComputedStyle(canvas);
    const seen = new Map<string, string>();
    const color = (css: string) => {
      const name = /^var\((--[\w-]+)\)$/.exec(css)?.[1];
      if (!name) return css;
      let value = seen.get(name);
      if (value === undefined) seen.set(name, (value = style.getPropertyValue(name).trim()));
      return value;
    };
    draw(ctx, { color, font: style.fontFamily }, active);
  });

  function at(event: MouseEvent) {
    const box = canvas!.getBoundingClientRect();
    const [x, y] = [event.clientX - box.left, event.clientY - box.top];
    return { x, y, index: hit(x, y) };
  }

  function move(event: PointerEvent) {
    const found = at(event);
    if (found.index !== (pointer?.index ?? -1)) onhover(pieces[found.index]?.node ?? null);
    pointer = found.index < 0 ? null : found;
  }

  function leave() {
    pointer = null;
    onhover(null);
  }

  function focusOn(index: number) {
    // A key only arrives with focus, also when the focus event did not (a window that was not the active one).
    focused = true;
    keyed = index;
    onhover(pieces[index]?.node ?? null);
  }

  function keys(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || !pieces.length) return;
    const step: Record<string, number> = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };
    const piece = pieces[keyed];
    if (event.key in step) focusOn(keyed < 0 ? 0 : (keyed + step[event.key] + pieces.length) % pieces.length);
    else if (event.key === "Home") focusOn(0);
    else if (event.key === "End") focusOn(pieces.length - 1);
    else if (piece && (event.key === "Enter" || event.key === " ")) onopen(piece.node);
    else if (piece && (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10"))) {
      const box = canvas!.getBoundingClientRect();
      const point = anchor(piece);
      onmenu(piece.node, box.left + point.x, box.top + point.y);
    } else return;
    event.preventDefault();
  }
</script>

<div class="box" bind:clientWidth={width} bind:clientHeight={height}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions, a11y_no_interactive_element_to_noninteractive_role -->
  <canvas bind:this={canvas} tabindex="0" role="application" aria-label={label} class:over={!!pieces[pointer?.index ?? -1]}
    onpointermove={move} onpointerleave={leave} onkeydown={keys}
    onfocus={() => (focused = true)} onblur={() => { focused = false; keyed = -1; onhover(null); }}
    onclick={(e) => { const found = pieces[at(e).index]; if (found) onopen(found.node); }}
    oncontextmenu={(e) => { e.preventDefault(); const found = pieces[at(e).index]; if (found) onmenu(found.node, e.clientX, e.clientY); }}></canvas>
  {#if tip}
    <div class="tip" style="left:{tip.x}px;top:{tip.y}px" aria-hidden="true"><b>{nodeName(tip.node)}</b><span>{fmt.disk(tip.node.size)}</span></div>
  {/if}
  <div class="said" aria-live="polite">{focused && keyed >= 0 && pieces[keyed] ? `${nodeName(pieces[keyed].node)}, ${fmt.disk(pieces[keyed].node.size)}` : ""}</div>
</div>

<style>
  .box { position: relative; width: 100%; height: 100%; overflow: hidden; }
  canvas { display: block; width: 100%; height: 100%; }
  canvas.over { cursor: pointer; }
  canvas:focus-visible { outline-offset: -2px; }
  .tip { position: absolute; pointer-events: none; display: flex; flex-direction: column; max-width: 180px; padding: 5px 9px; border-radius: 8px; background: var(--card-2); border: 1px solid var(--line-2); box-shadow: var(--shadow); font-size: 12px; z-index: 2; }
  .tip b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tip span { color: var(--text-2); }
  .said { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
</style>
