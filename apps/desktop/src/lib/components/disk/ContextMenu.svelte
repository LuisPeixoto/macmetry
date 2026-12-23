<script lang="ts">
  let { x, y, title, items, onclose }: { x: number; y: number; title: string; items: { label: string; run: () => void }[]; onclose: () => void } = $props();

  let menu = $state<HTMLDivElement>();
  let width = $state(0);
  let height = $state(0);
  let innerWidth = $state(0);
  let innerHeight = $state(0);

  $effect(() => {
    const before = document.activeElement as HTMLElement | null;
    menu?.querySelector("button")?.focus();
    return () => before?.focus?.();
  });

  function keys(e: KeyboardEvent) {
    if (e.key === "Escape") { e.preventDefault(); onclose(); return; }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp" && e.key !== "Tab") return;
    e.preventDefault();
    const buttons = [...menu!.querySelectorAll("button")];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const step = e.key === "ArrowUp" || (e.key === "Tab" && e.shiftKey) ? -1 : 1;
    buttons[(at + step + buttons.length) % buttons.length]?.focus();
  }
</script>

<svelte:window bind:innerWidth bind:innerHeight onblur={onclose} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="veil" onclick={onclose} oncontextmenu={(e) => { e.preventDefault(); onclose(); }}></div>
<div bind:this={menu} bind:offsetWidth={width} bind:offsetHeight={height} class="menu card" role="menu" tabindex="-1" onkeydown={keys}
  style="left:{Math.max(8, Math.min(x, innerWidth - width - 8))}px;top:{Math.max(8, Math.min(y, innerHeight - height - 8))}px">
  <div class="title muted">{title}</div>
  {#each items as item (item.label)}
    <button type="button" role="menuitem" onclick={() => { onclose(); item.run(); }}>{item.label}</button>
  {/each}
</div>

<style>
  .veil { position: fixed; inset: 0; z-index: 20; }
  .menu { position: fixed; z-index: 21; width: 220px; padding: 6px; display: flex; flex-direction: column; }
  .title { padding: 4px 10px; font-size: 11px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  button { border: 0; background: transparent; text-align: left; padding: 6px 10px; border-radius: 7px; cursor: pointer; }
  button:hover, button:focus-visible { background: var(--card-2); }
</style>
