<script lang="ts">
  import type { WidgetCard } from "../../widgets.ts";

  let { card, unlocked = false }: { card: WidgetCard; unlocked?: boolean } = $props();
  // The unit is written smaller, so a long one does not push the number out of the card.
  const parts = $derived(card.value.split(/\s(?=[^\d\s]+$)/));
</script>

<section class:unlocked>
  <div class="name">{card.name}</div>
  <div class="value num">{parts[0]}{#if parts[1]}<small>{parts[1]}</small>{/if}</div>
  <!-- Kept when empty, so the values of all cards line up. -->
  <div class="note">{card.note ?? " "}</div>
</section>

<style>
  section { height: 120px; padding: 14px 16px; border-radius: 20px; background: color-mix(in srgb, var(--panel) 88%, transparent); border: 1px solid var(--line-2); display: flex; flex-direction: column; justify-content: space-between; min-width: 0; }
  .unlocked { border-color: var(--accent); }
  .name { font-size: 11px; font-weight: 650; letter-spacing: 0.06em; text-transform: uppercase; color: var(--text-3); }
  .value { font-size: 30px; font-weight: 660; letter-spacing: -0.02em; white-space: nowrap; }
  .value small { margin-left: 4px; font-size: 16px; font-weight: 600; color: var(--text-2); }
  .note { font-size: 12px; color: var(--text-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
</style>
