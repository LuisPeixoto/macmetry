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
  import HealthTab from "../disk/HealthTab.svelte";
  import NeedScan from "../disk/NeedScan.svelte";
  import MapTab from "../disk/MapTab.svelte";
  import RemoveDialogs from "../disk/RemoveDialogs.svelte";
  import Summary from "../disk/Summary.svelte";
  import VolumesTab from "../disk/VolumesTab.svelte";

  // The volume that holds what was analyzed, else the startup disk.
  const volume = $derived.by(() => {
    const volumes = live.snapshot?.disks?.volumes ?? [];
    const root = store.status?.root || "/";
    return volumes.filter((v) => v.mount_point === root || root.startsWith(`${v.mount_point.replace(/\/$/, "")}/`)).sort((a, b) => b.mount_point.length - a.mount_point.length)[0];
  });

  onMount(() => void store.init());

  const tabs = $derived<{ value: DiskTab; label: string }[]>([
    { value: "map", label: t("disk.tab.map") },
    { value: "files", label: t("disk.tab.files") },
    { value: "clean", label: t("disk.tab.clean") },
    { value: "activity", label: t("disk.tab.activity") },
    { value: "volumes", label: t("disk.tab.volumes") },
    { value: "health", label: t("disk.tab.health") },
  ]);
</script>

<ViewHeader title={t("nav.disk")} subtitle={volume ? `${volume.name} · ${t("overview.free_of", { free: fmt.disk(volume.free), total: fmt.disk(volume.total) })}` : ""}>
  {#snippet actions()}
    <Segmented label={t("disk.tabs")} value={store.tab} onchange={(v) => (store.tab = v)} options={tabs} />
  {/snippet}
</ViewHeader>

<Summary />

{#if store.error}<p class="error" role="alert">{store.error}</p>{/if}

{#if store.tab === "volumes"}<VolumesTab />
{:else if store.tab === "health"}<HealthTab />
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
