<script lang="ts">
  import { onMount } from "svelte";
  import { diskStore as store, type DiskTab } from "../../stores/disk.svelte.ts";
  import { live } from "../../stores/live.svelte.ts";
  import { fmt } from "../../stores/fmt.svelte.ts";
  import { t } from "../../stores/i18n.svelte.ts";
  import Segmented from "../ui/Segmented.svelte";
  import ViewHeader from "../layout/ViewHeader.svelte";
  import ActivityTab from "../disk/ActivityTab.svelte";
  import Basket from "../disk/Basket.svelte";
  import CleanTab from "../disk/CleanTab.svelte";
  import FilesTab from "../disk/FilesTab.svelte";
  import NeedScan from "../disk/NeedScan.svelte";
  import MapTab from "../disk/MapTab.svelte";
  import RemoveDialogs from "../disk/RemoveDialogs.svelte";
  import VolumesTab from "../disk/VolumesTab.svelte";

  const startup = $derived(live.snapshot?.disks?.volumes.find((v) => v.mount_point === "/"));

  onMount(() => void store.init());

  const tabs = $derived<{ value: DiskTab; label: string }[]>([
    { value: "map", label: t("disk.tab.map") },
    { value: "files", label: t("disk.tab.files") },
    { value: "clean", label: t("disk.tab.clean") },
    { value: "activity", label: t("disk.tab.activity") },
    { value: "volumes", label: t("disk.tab.volumes") },
  ]);
</script>

<ViewHeader title={t("nav.disk")} subtitle={startup ? `${startup.name} · ${t("overview.free_of", { free: fmt.disk(startup.free), total: fmt.disk(startup.total) })}` : ""}>
  {#snippet actions()}
    <Segmented label={t("disk.tabs")} value={store.tab} onchange={(v) => (store.tab = v)} options={tabs} />
  {/snippet}
</ViewHeader>

{#if store.error}<p class="error" role="alert">{store.error}</p>{/if}

{#if store.tab === "volumes"}<VolumesTab />
{:else if store.tab === "map"}<MapTab />
{:else if store.tab === "activity"}<ActivityTab />
{:else if !store.status?.result || store.status.running}<NeedScan />
{:else if store.tab === "files"}<FilesTab />
{:else}<CleanTab />{/if}

<Basket />
<RemoveDialogs />

<style>
  .error { margin: 0 28px 8px; color: var(--bad); user-select: text; -webkit-user-select: text; }
</style>
