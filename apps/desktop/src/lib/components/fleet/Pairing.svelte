<script lang="ts">
  // Pairing, from choosing the other Mac to comparing the code. Closing gives it up.
  import { onMount } from "svelte";
  import { getBackend } from "../../api.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import type { FleetStatus } from "../../types.ts";
  import Dialog from "../disk/Dialog.svelte";
  import Button from "../ui/Button.svelte";

  let { status, onclose }: { status: FleetStatus; onclose: () => void } = $props();

  let address = $state("");
  let error = $state("");
  const pairing = $derived(status.pairing);

  onMount(() => void act((b) => b.fleetPairOpen()));

  async function act(what: (backend: Awaited<ReturnType<typeof getBackend>>) => Promise<unknown>) {
    try { await what(await getBackend()); error = ""; } catch (e) { error = String(e); }
  }
  async function close() {
    await act((b) => b.fleetPairClose());
    onclose();
  }
  const connect = (to: string) => act((b) => b.fleetPairWith(to));
</script>

<Dialog title={t("fleet.pair_dialog")} onclose={close}>
  {#if pairing.state === "code" || pairing.state === "confirming"}
    <p>{t("fleet.code_text", { name: pairing.name })}</p>
    <p class="code num">{pairing.code}</p>
  {/if}

  {#if pairing.state === "code"}
    <div class="buttons">
      <Button kind="danger" onclick={() => act((b) => b.fleetPairDecide(false))}>{t("fleet.mismatch")}</Button>
      <Button kind="primary" onclick={() => act((b) => b.fleetPairDecide(true))}>{t("fleet.match")}</Button>
    </div>
  {:else if pairing.state === "confirming"}
    <p class="muted" role="status">{t("fleet.confirming")}</p>
  {:else if pairing.state === "connecting"}
    <p class="muted" role="status">{t("fleet.connecting")}</p>
  {:else if pairing.state === "done"}
    <p role="status">{t("fleet.done", { name: pairing.name })}</p>
  {:else}
    {#if pairing.state === "failed"}<p class="msg" role="alert">{t(`fleet.failed.${pairing.reason}`)}</p>{/if}
    <p>{t("fleet.pair_how")}</p>
    <h3>{t("fleet.found")}</h3>
    {#each status.found as mac (mac.address)}
      <div class="found"><span>{mac.name} <span class="muted">{mac.address}</span></span><Button onclick={() => connect(mac.address)}>{t("fleet.connect")}</Button></div>
    {:else}
      <p class="muted">{t("fleet.found_none")}</p>
    {/each}
    <form onsubmit={(e) => { e.preventDefault(); void connect(address); }}>
      <input type="text" bind:value={address} aria-label={t("fleet.address")} placeholder={t("fleet.address")} autocomplete="off" spellcheck="false" />
      <Button disabled={!address.trim()} onclick={() => connect(address)}>{t("fleet.connect")}</Button>
    </form>
    {#if status.address}<p class="muted">{t("fleet.address_mine", { address: status.address })}</p>{/if}
  {/if}

  {#if error}<p class="msg" role="alert">{error}</p>{/if}
  {#if pairing.state !== "code"}
    <div class="buttons"><Button onclick={close}>{t("fleet.close")}</Button></div>
  {/if}
</Dialog>

<style>
  .code { font-size: 40px; font-weight: 700; letter-spacing: 0.18em; text-align: center; margin: 8px 0 16px; user-select: text; -webkit-user-select: text; }
  h3 { font-size: 11px; letter-spacing: 0.05em; text-transform: uppercase; color: var(--text-3); margin: 12px 0 4px; }
  .found, form { display: flex; justify-content: space-between; align-items: center; gap: 10px; padding: 6px 0; }
  input { flex: 1; min-width: 0; height: 30px; border-radius: 9px; border: 1px solid var(--line-2); background: var(--card-2); color: var(--text); font: inherit; padding: 0 10px; }
  .msg { color: var(--bad); }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 14px; }
</style>
