<script lang="ts">
  // What opens with the Mac. Only the person's own agents can be turned off here, after they confirm.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { StartupItem } from "../../types.ts";
  import Dialog from "../disk/Dialog.svelte";
  import Button from "../ui/Button.svelte";
  import Card from "../ui/Card.svelte";

  let items = $state.raw<StartupItem[] | null>(null);
  let asking = $state.raw<StartupItem | null>(null);
  let error = $state("");

  async function read() {
    try { items = await (await getBackend()).startupList(); }
    catch (e) { error = String(e); items = []; }
  }
  onMount(() => void read());

  async function confirm() {
    const item = asking;
    asking = null;
    if (!item) return;
    error = "";
    try { await (await getBackend()).startupSet(item.label, !item.enabled); }
    catch (e) { error = String(e); }
    await read();
  }
  const openSettings = async () => {
    try { await (await getBackend()).startupOpenSettings(); } catch (e) { error = String(e); }
  };
</script>

<Card title={t("startup.title")} icon="settings" pad={false}>
  {#snippet actions()}<Button onclick={openSettings}>{t("startup.settings")}</Button>{/snippet}
  {#if error}<p class="msg" role="alert">{error}</p>{/if}
  {#if items?.length}
    <div class="tablewrap">
      <table class="table">
        <thead><tr><th>{t("startup.item")}</th><th>{t("startup.kind")}</th><th class="r">{t("startup.memory")}</th><th>{t("startup.state")}</th><th></th></tr></thead>
        <tbody>
          {#each items as item (`${item.kind}:${item.label}`)}
            <tr>
              <td title={item.file ?? item.label}>{item.name}{#if item.developer}<span class="muted">{` · ${item.developer}`}</span>{:else if item.name !== item.label}<span class="muted">{` · ${item.label}`}</span>{/if}</td>
              <td>{t(`startup.kind.${item.kind}`)}</td>
              <td class="r num">{item.memory_bytes == null ? "–" : fmt.bytes(item.memory_bytes)}</td>
              <td class:off={!item.enabled}><span aria-hidden="true">{item.enabled ? "●" : "○"}</span> {t(item.blocked ? "startup.blocked" : item.enabled ? "startup.on" : "startup.off")}</td>
              <td class="r">{#if item.can_toggle}<Button onclick={() => (asking = item)}>{t(item.enabled ? "startup.turn_off" : "startup.turn_on")}</Button>{/if}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p class="muted note">{t("startup.note")}</p>
  {:else if items}
    <p class="muted note">{t("startup.none")}</p>
  {/if}
</Card>

{#if asking}
  <Dialog title={t(asking.enabled ? "startup.confirm_off" : "startup.confirm_on", { name: asking.name })} onclose={() => (asking = null)}>
    <p>{t(asking.enabled ? "startup.confirm_off_text" : "startup.confirm_on_text")}</p>
    <p class="muted">{asking.label}</p>
    <div class="buttons">
      <Button onclick={() => (asking = null)}>{t("apps.cancel")}</Button>
      <Button kind="primary" onclick={confirm}>{t(asking.enabled ? "startup.turn_off" : "startup.turn_on")}</Button>
    </div>
  </Dialog>
{/if}

<style>
  .tablewrap { padding: 0 10px; overflow-x: auto; }
  .off { color: var(--text-2); }
  .note, .msg { margin: 10px 18px 14px; font-size: 12px; }
  .msg { color: var(--bad); }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 14px; }
</style>
