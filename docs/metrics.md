# Metrics

Every number macmetry shows is one of these, and each has a stable key (for example `cpu.total`) that the history, the
alerts, the command line and the MCP server all share. `macmetry metrics` lists them.

A part your Mac does not have is **absent, never zero**. A desktop has no battery, an Intel Mac has no efficiency
cores, and a Mac that does not share its temperatures shows no temperature card.

## CPU

| Key | What it is |
|---|---|
| `cpu.total` | Percent of all cores that was not idle, over the last reading |
| `cpu.user`, `cpu.system` | The user and system share of that time |
| `cpu.load1` | Load average over one minute |

Per-core bars come from the kernel's tick counters. On Apple silicon the cores are split into efficiency and
performance, with a cluster usage and frequency. On Intel macOS shows only the **nominal** frequency without
administrator rights, and macmetry says so.

## Memory

| Key | What it is |
|---|---|
| `memory.used_pct`, `memory.used` | App memory + wired + compressed, as Activity Monitor's "Memory Used" |
| `memory.pressure` | 0 normal, 1 warning, 2 critical |
| `memory.swap_used` | Swap in use |
| `memory.page_outs` | Pages written to disk per second |

**Cached files** are memory macOS keeps only because there is room, and gives back at once when an app needs it, so a
full bar is not a problem. Watch the **pressure** instead.

Beside these, the Memory screen shows how much compressed memory holds, compressions and decompressions per second,
swapping in and out, memory summed by app and the apps whose memory only climbed.

## Disk and network

| Key | What it is |
|---|---|
| `disk.read_bps`, `disk.write_bps` | Throughput summed over the physical disks |
| `disk.free_pct` | Free space on the startup volume |
| `disk.failing_drives` | Drives graded Replace soon |
| `disk.wear_pct`, `disk.spare_pct` | The most worn drive's life used, and the lowest spare |
| `temp.drive` | The hottest drive. These four come from [drive health](drive-health.md), read every half hour |
| `net.rx_bps`, `net.tx_bps` | Download and upload, summed over the interfaces that are not loopback |

Disk sizes use 1000s, as Finder does, and memory uses 1024s, as Activity Monitor does. Network addresses appear in the
window and the command line, and are **never** sent to an AI assistant.

The Disk screen also shows, without a history key:

- **Latency**: the average time one read or write took in the last interval, and **requests in flight**, the average
  queue depth. Both are hidden when the driver does not report times.
- **Space macOS can free**: what it would purge if something important needed it.
- **Written per day**, from the recorded write rate (time macmetry was not running is missing), and **by app** today.
- **Local Time Machine snapshots**, by date. macOS does not say how much space they hold, so none is shown.

## GPU, sensors and power

| Key | What it is |
|---|---|
| `gpu.utilization`, `gpu.temperature` | The busiest GPU's usage and temperature, where the driver reports them |
| `temp.cpu`, `temp.max` | The hottest CPU sensor, and the hottest sensor of all |
| `fan.rpm` | The fastest fan |
| `power.cpu`, `power.gpu`, `power.system` | Watts, where the Mac reports them |
| `power.parts` | The processor, graphics and other parts that report their power, added together. Less than the whole Mac |
| `thermal.pressure` | 0 nominal, 1 moderate, 2 heavy, 3 throttling, 4 cooling down |
| `temp.above_usual` | Degrees the hottest sensor is above its usual at this hour (desktop app) |
| `apps.unusual` | How many apps are far above their usual (desktop app) |
| `apps.memory_growth` | The memory the fastest growing app gained over six hours (desktop app) |
| `apps.awake_on_battery` | Apps keeping the Mac awake while on battery (desktop app) |

The GPU screen also shows **Renderer** and **Tiler** use where the driver reports them (Apple silicon), use **by
process**, and the connected displays with resolution and refresh rate. Displays' serial numbers are not read.

See [Sensors, power and what each Mac can report](sensors.md) for where each one comes from.

## Battery

`battery.percent`, `battery.temperature`, `power.on_ac` (1 on the charger, 0 on battery) and `display.on` (the screen
lit, recorded on laptops). The window also shows health (maximum capacity against design), capacity in mAh, voltage of
each cell, cycles, power in watts, time remaining, the charger and how fast it drains. See
[Energy and battery](energy.md).

## Processes

CPU is a percentage of **one core**, so 200% means two cores. Memory is the physical footprint, the figure Activity
Monitor shows. Only the current user's processes are visible without administrator rights. [Processes](processes.md)
describes the other columns.

## Beside every number

Live charts and tiles say the **lowest, average, highest and direction** over the readings on screen (about five
minutes at one a second).
