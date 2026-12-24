# MCP tools

<!-- Generated from the server by `UPDATE_MCP_DOCS=1 cargo test -p macmetry-mcp --test docs`. Do not edit by hand. -->

Every tool only reads. Start the server with `macmetry mcp`; see [the MCP guide](mcp.md).

## `app_usage`: What apps used

Which apps used the CPU, memory and disk over the last hours or days, from the history macmetry recorded (the app or `macmetry record` must have been running, with app history on). Without `app`, each app's totals, the biggest writers first; with it, that app over time. CPU is a percentage of one core. Energy, in joules, is given only where the Mac counts it (Apple silicon). Only app names are recorded: no paths or arguments.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `app` | string | no | One app's name, to see it over time. Leave out for the totals of every app. |
| `limit` | integer | no | How many apps, or points of one app, to return at most (1 to 100, default 15). |
| `since` | string | no | How far back to look: 15m, 6h or 7d (default 24h; the history keeps 30 days). |

## `battery`: Battery

The battery: charge, whether it is charging, health (maximum capacity against design), cycle count, temperature and power. A Mac without a battery says so.

No arguments.

## `devices`: Connected devices

What is plugged in: USB and Thunderbolt devices with the speed each runs at and, where the device says so, the fastest it supports; `slow` lists the ones held back by a port, cable or hub; battery levels of wireless accessories. Device names are what the devices call themselves and can contain a person's name. Serial numbers and addresses are never read out.

No arguments.

## `diagnose`: Why is it slow

Why this Mac may be slow right now: the findings, worst first, each naming the app behind it when one stands out, with the readings beside what is usual at this hour. Ask this first when someone says their Mac is slow. The findings are rules of thumb, so check them against the evidence.

No arguments.

## `drive_health`: Drive health

Whether the physical drives are healthy, from what each one reports about itself (SMART): a grade with its reasons, life used, spare space, temperature, bytes written and errors. A number a drive does not report is null, not zero; most USB drives report nothing. A lifetime estimate appears after two weeks of recorded history. Serial numbers are never returned.

No arguments.

## `energy_usage`: Energy used

How much energy this Mac used per day, from the recorded history, and its cost when the person set a price in the app. A day marked `parts` counts only the processor and the graphics, so the Mac drew more than that from the wall; time macmetry was not recording is missing.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `days` | integer | no | How many days, today included (1 to 31, default 7). |

## `history_query`: History of a metric

How one metric changed over the last minutes, hours or days, from the history macmetry recorded (the app, or `macmetry record`, must have been running). Each point has the average, lowest and highest value of the time it covers. The history keeps 24 hours at one second and 30 days at one minute.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `metric` | string | yes | The metric's key, for example cpu.total or temp.max. list_metrics shows them all. |
| `points` | integer | no | How many points to return at most (2 to 500, default 60). Each point has the average, lowest and highest value of the time it covers, so a short spike is not lost. |
| `since` | string | no | How far back to look: 30s, 15m, 6h or 7d (default 1h; the history keeps 30 days). |

## `keeping_awake`: What keeps the Mac awake

Which apps keep this Mac or its display from sleeping right now, what each one holds awake and for how long. The words a program gave as its reason are not included, since they can name a document or a site.

No arguments.

## `list_metrics`: List metrics

Every metric the history and the watches understand: its key, name and unit.

No arguments.

## `network_usage`: Network use by app

Which apps use the network: what each one moves now (measured over about a second) and, from the recorded history, today and this month, with how good the connection is (kind, link speed, VPN on or off, Wi-Fi signal). Bytes and app names only: no addresses, router, DNS servers or destinations. `apps_now` and `recorded` are null when they cannot be read.

No arguments.

## `processes`: Busiest processes

The busiest processes, sorted by CPU, memory or disk use, with their CPU percentage (of one core, so 200 means two cores), memory footprint, threads, user and disk throughput. Only processes of the current user are visible without administrator rights.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `filter` | string | no | Only processes whose name contains this text (case-insensitive). |
| `limit` | integer | no | How many processes to return (1 to 100, default 15). |
| `sort` | string | no | What to sort by: cpu, memory, disk_read, disk_write, wakeups, threads, cpu_time or name (default cpu). |

## `sensors`: Temperatures, fans and power

Temperatures (CPU cores, GPU, storage, battery...), fan speeds, power draw by component and thermal pressure. A hot Mac that is not slowing down has `nominal` pressure; `moderate`, `heavy` and `trapping` mean macOS is reducing speed to cool off.

No arguments.

## `snapshot`: Measure now

Measure everything now: CPU (total, per core), memory (used, wired, compressed, swap, pressure), disks (space and throughput), network (speed per interface, no addresses), GPU, temperatures and fans, power, battery, thermal pressure and the busiest processes. Parts this Mac does not have are left out. Use `sections` to ask for only what you need.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `processes` | integer | no | How many of the busiest processes to include (0 to 50, default 5). |
| `sections` | list of string | no | Only these parts: any of cpu, memory, disks, network, gpus, sensors, power, battery, thermal, processes. Leave out for everything. Asking for fewer parts saves tokens. |
| `wait_ms` | integer | no | How long to measure before answering, in milliseconds (200 to 5000, default 1000). Rates such as CPU use and network speed need a little time to mean anything. |

## `system_info`: About this Mac

Describe this Mac: model, chip, architecture (Intel or Apple silicon), cores, memory and macOS version, and which kinds of readings it can provide (a desktop has no battery; Intel has no efficiency cores). Start here.

No arguments.

## `timeline`: What happened

What happened to this Mac, oldest first: restarts, sleeps, slowing because of heat, the charger, alerts, app crashes, kernel panics and processor spikes with the app behind each. Times are Unix milliseconds. Apps are named only for the time their use was being recorded.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `since` | string | no | How far back to look, such as 6h or 7d (default 24h, at most 30d). |

## `watch_read`: Read a watch

Read what a watch collected. Pass the previous call's `next_since_ms` as `since_ms` to get only the new readings.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `id` | string | yes | The id watch_start returned. |
| `since_ms` | integer | no | Only readings after this time, in milliseconds since the epoch (the `next_since` of the previous read). Leave out for everything kept. |

## `watch_start`: Start a watch

Start following a few metrics live, for example while you ask the person to open an app. Readings are kept in a short buffer; call watch_read to get them and watch_stop when done. At most 4 watches run at once, and one nobody reads for 5 minutes stops by itself.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `interval_secs` | number | no | Seconds between readings (1 to 60, default 2). |
| `max_points` | integer | no | How many readings to keep (10 to 600, default 300). Older ones are dropped. |
| `metrics` | list of string | yes | The metrics to follow (1 to 10 keys, see list_metrics). |

## `watch_stop`: Stop a watch

Stop a watch started with watch_start and free it. Call it when you have the readings you need; a watch left running keeps measuring until it goes unread for 5 minutes.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `id` | string | yes | The id watch_start returned. |

# Disk tools

These answer with file and folder paths, so they exist only when the server is started with `macmetry mcp --allow-disk-paths`.

## `disk_activity`: Disk activity

Which processes are reading and writing the disk right now, and files they have open. Only the person's own processes: those of macOS need the full trace in the app.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `seconds` | integer | no | Seconds to measure (1 to 10, default 2). |

## `disk_cleanup`: Cleanup suggestions

Things that are usually safe to remove or worth a look: build folders, dependencies, simulators, old installers and caches. It only lists them; the person removes them in the macmetry app.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `path` | string | no | The absolute path of the folder to look in (default: the home folder). |

## `disk_duplicates`: Duplicate files

Files with identical content under a folder, compared byte by byte. Apps, caches, the Library, photo libraries and files only in iCloud are left out. It reads the files, so it can take minutes.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `limit` | integer | no | How many groups to return (1 to 100, default 20). |
| `min_mb` | integer | no | Only files of at least this many megabytes (default 1, at least 1). |
| `path` | string | no | The absolute path of the folder to compare (default: the home folder). A large folder takes minutes. |

## `disk_growth`: What grew

Which folders grew between the last two analyses the person ran in the macmetry app or with `macmetry disk scan`.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `path` | string | no | The folder or volume that was analyzed before (default `/`). |

## `disk_largest`: Largest files

The largest files under a folder, optionally only old ones or one kind.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `category` | string | no | Only one kind: apps, developer, video, photos, documents, caches, other or system. |
| `limit` | integer | no | How many files to return (1 to 100, default 20). |
| `min_mb` | integer | no | Only files of at least this many megabytes (1 MB is 1000000 bytes, default 100, at least 1). |
| `older_than_days` | integer | no | Only files not changed for this many days. |
| `path` | string | no | The absolute path of the folder to look in (default: the home folder). |

## `disk_scan`: Measure a folder

What fills a folder or a disk: its biggest folders and files, with their sizes. Reading a whole startup disk takes some seconds; other disks can take minutes.

| Argument | Type | Required | What it is |
|---|---|---|---|
| `limit` | integer | no | How many entries to return (1 to 100, default 20). |
| `path` | string | no | The absolute path of the folder or volume to measure (default `/`, the startup disk). |

