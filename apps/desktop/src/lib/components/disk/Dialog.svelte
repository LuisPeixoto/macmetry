<script lang="ts">
  import type { Snippet } from "svelte";
  let { title, onclose, children, danger = false, width = 500 }: { title: string; onclose: () => void; children: Snippet; danger?: boolean; width?: number } = $props();

  // The native dialog keeps the focus inside, closes with Escape and gives the focus back.
  function show(node: HTMLDialogElement) {
    node.showModal();
    return () => node.close();
  }
</script>

<dialog {@attach show} class="card" class:danger aria-label={title} style="width:{width}px" oncancel={(e) => { e.preventDefault(); onclose(); }}>
  <h2>{title}</h2>
  {@render children()}
</dialog>

<style>
  dialog { margin: auto; color: var(--text); max-width: calc(100vw - 40px); max-height: calc(100vh - 40px); padding: 20px; }
  dialog::backdrop { background: rgba(0, 0, 0, 0.55); }
  dialog.danger { border-color: var(--bad); }
  h2 { margin: 0 0 8px; font-size: 18px; }
</style>
