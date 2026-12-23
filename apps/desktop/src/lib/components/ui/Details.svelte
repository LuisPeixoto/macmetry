<script lang="ts">
  // A section that stays closed until asked for, and remembers that it was opened.
  import type { Snippet } from "svelte";
  import { t } from "../../stores/i18n.svelte.ts";

  let { id, title, children }: { id: string; title?: string; children: Snippet } = $props();

  const key = () => `macmetry.details.${id}`;
  function saved() {
    try { return localStorage.getItem(key()) === "1"; } catch { return false; }
  }
  let open = $state(saved());

  function toggled(e: Event) {
    open = (e.currentTarget as HTMLDetailsElement).open;
    try { localStorage.setItem(key(), open ? "1" : "0"); } catch { /* storage can be unavailable */ }
  }
</script>

<details {open} ontoggle={toggled}>
  <summary>{title ?? t("details.title")}</summary>
  <div class="body">{@render children()}</div>
</details>

<style>
  summary { cursor: pointer; font-weight: 600; color: var(--text-2); padding: 6px 2px; }
  summary:hover { color: var(--text); }
  .body { display: flex; flex-direction: column; gap: 14px; padding-top: 8px; }
</style>
