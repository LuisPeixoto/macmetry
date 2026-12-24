# Roadmap

macmetry grows in phases. Each phase ends with a release. Items are roughly in priority order inside a phase. Ideas
and pull requests are welcome; open an issue to discuss anything large first.

macmetry is for macOS only, on Intel (x86_64) and Apple silicon (arm64). Every metric ships working on both
architectures where the hardware has it, and a card that a Mac cannot supply is hidden instead of showing zeros.

Phases 4 to 10 follow the [product design](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM); each one links its screens, and
[Design](design.md#product-design) says how to use them. The links open only for people the design is shared with.

## ✅ Phase 1: Observe everything (v0.1)

**Collectors** for the system, **CPU** (per core and per cluster, load average, frequency on Apple silicon, thermal
pressure), **memory** (app, wired, compressed, cached, swap, pressure, paging), **disk** (volumes, throughput per
physical disk), **network** (per interface, with its type), **GPU** (usage, memory, clocks; temperature, power and fan
on AMD), **sensors** (temperatures and fans from the SMC, and the HID temperature sensors of Apple silicon),
**power** (Intel package energy counters and the Apple silicon energy model), **battery** and **processes**
(see [Metrics](metrics.md), [Sensors](sensors.md)) · three faces on one core: a **Tauri app** with a menu bar item and
popover, the **`macmetry` command line** ([CLI](cli.md)) and a **read-only MCP server** ([MCP](mcp.md)) ·
**history** in SQLite ([History](history.md)) · **alerts** with notifications ([Alerts](alerts.md)) · **CSV and JSON
export** · English and Brazilian Portuguese, dark and light · opt-in live tests and a fixture capture script for other
Macs.

Not done in this phase, and carried forward: confirming the Apple silicon collectors on real hardware, replacing the
synthetic battery fixtures with real captures, and signing and notarizing the builds.

## Phase 2: What fills the disk, and who is using it (v0.2)

An interactive map of the disk as rings, blocks or a tree, with a way into every folder · the largest and the oldest
files, duplicates, cleanup suggestions that say what each thing is and how it comes back, and what grew since the last
scan · removal through the Trash or, after a second confirmation, for good · live activity by process with real names
and open files, and an optional full trace of every read and write that asks for an administrator password for the
session · the same readings on the command line, and in the MCP server only when asked for.

## Phase 3: Is the disk healthy? (v0.3)

The health of each physical drive as macOS reports it (NVMe and SATA SMART, read only, no password): wear, spare,
temperature, bytes written and errors, with a plain verdict and the reason · a daily history and a cautious lifetime
estimate · health alerts · the same on the command line and in the MCP server · real application icons for processes
and canvas disk maps.

## ✅ Phase 4: Richer readings (v0.4)

Design:
[Overview](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Main) ·
[Processes](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Processos) ·
[App page](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-App) ·
[CPU](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-CPU) ·
[Memory](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Memoria) ·
[GPU](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-GPU) ·
[Disk](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Disco) ·
[Sensors](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Sensores) ·
[Settings, theme](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Ajustes) ·
[Dark](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-MainEscuro)

More of what macOS already knows, on the screens that exist. Each screen keeps the essentials in view and puts the rest
under **Details**, and costly readings run only while their screen is open.

- **Processes**: parent and tree, grouping by app, path, time open, total CPU time, peak memory, wakeups, native, Intel
  or Rosetta, and the developer's signature · quitting a process, with a confirmation and protected system processes.
- **App page**: one app's CPU, memory, disk and history together; energy and network join it in their phases.
- **CPU**: a heat map per core, time at each frequency (Apple silicon), time slowed by heat, and what wakes the CPU
  most.
- **Memory**: compression ratio, compressions and swapping per second, memory summed by app, and apps that only grow.
- **GPU**: usage per engine and per process where the driver reports it, and displays with resolution and refresh rate.
- **Disk**: latency, queue depth, purgeable space, Time Machine snapshots, and data written per day and per app.
- **Sensors**: voltages and currents, lowest and highest of the session, distance to the limit, and fan speed against
  temperature and load.
- **Every screen**: lowest, average, highest and trend beside the current value.
- **Light theme by default**; dark and following the system stay as choices in Settings.

Not in v0.4, because no reading was found or it is not written yet: **time at each frequency**, the **distance to a
temperature limit** (the Mac reports no limit) and the **size** of Time Machine snapshots. The Apple silicon readings
are tested with fixtures only.

## ✅ Phase 5: Deeper energy (v0.5)

Design:
[Energy and battery](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Energia) ·
[App page](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-App)

- **Energy per process and per app**, and power over time in kWh with a cost estimate per day and month.
- **Battery**: a drain timeline, capacity in mAh (now and by design), health over time, voltage per cell, time since the
  last charge, and drain with the screen on and asleep.
- **What keeps the Mac awake**: which app is holding off sleep, and for how long.

Not in v0.5: **energy per app on Intel**, where the kernel counts none and nothing is estimated. The battery and the
Apple silicon energy readings are tested with made-up data only, and still need a real laptop.

## ✅ Phase 6: Why is my Mac slow? (v0.6)

Design:
[Why is my Mac slow?](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Diagnostico) ·
[Timeline](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-LinhaDoTempo) ·
[Alerts](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Alertas) ·
[Overview banner](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Main)

- **Who caused it**: the busiest processes recorded with the history, so a spike from yesterday names its app. Only the
  top few are kept, at a slower pace, to stay light with the window closed.
- **A timeline of the Mac**: restarts, sleep and wake, app crashes, kernel panics, alerts and spikes in one sequence,
  and the same events marked on the charts.
- **Compared with your normal**: each reading against what this Mac usually shows at that hour, and a notice when an app
  or a sensor drifts away from it.
- **A diagnosis in plain words**, with the evidence and a suggested action, in the app, the command line and the MCP
  server.
- **Alerts that say who**, with actions: quit the app, silence the alert or run a Shortcut.
- **Comparing two time ranges**, such as before and after an update.
- **Forecasts**, such as when the disk will be full, and a **health report** of the Mac as HTML or PDF.

## ✅ Phase 7: Network and peripherals (v0.7)

Design:
[Network](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Rede) ·
[Peripherals](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Perifericos)

- **Network per app**, with open connections, and usage per day and month.
- **The connection**: link speed, gateway, DNS servers and active VPN · Wi-Fi quality (signal, noise, channel, rate) ·
  latency and DNS probes the user turns on.
- **Peripherals**: battery of Bluetooth devices, and USB and Thunderbolt devices with the speed they really
  connected at.

Not confirmed on hardware, and carried forward: Wi-Fi quality, an active VPN, Thunderbolt and Bluetooth batteries.

## ✅ Phase 8: At a glance (v0.8)

Design:
[At a glance](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Relance)

- **A richer menu bar**: small charts, several items and a layout the user arranges.
- **Desktop widgets** and a compact window.
- **Shortcuts and AppleScript** support.

## Phase 9: Beyond one Mac (v0.9)

Design:
[Apps and startup](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Desinstalador) ·
[My Macs](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Frota) ·
[Settings](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Ajustes)

- **Uninstaller and startup items**, on the same safe removal as the disk map.
- **Several Macs in one panel**, over the local network and off by default. macmetry makes no network connections today beyond the latency probe you can turn on,
  so the privacy promise is reviewed first.
- **Export to Prometheus and OpenTelemetry** for people who monitor a fleet of Macs.

## Phase 10: Benchmarks (v0.10)

Design:
[Summary](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-Benchmark) ·
[CPU](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-BenchCPU) ·
[Memory](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-BenchMemoria) ·
[GPU](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-BenchGPU) ·
[Disk](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-BenchDisco) ·
[Local network](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-BenchRede) ·
[Stress](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-BenchEstresse) ·
[Dark](https://claude.ai/artifact/Dpo1Y8KjQB48WFGAXWgapM#artboard-BenchmarkEscuro)

- **Tests the user starts**, all together, one component or a single test: CPU (integer, floating point, compression,
  cryptography, performance or efficiency cores), memory (read, write, copy, latency, under pressure), GPU (compute,
  rendering, geometry, video, machine learning) and disk (sequential, random, sustained write, or read only).
- **Options**: quick, full or custom profiles, repetitions, a pause to cool down, a temperature that stops the run, and
  a schedule.
- **Stress test**: a continuous load the user chooses, charting performance, temperature and fans, that stops at a limit.
- **Local network**: speed, latency and loss between two paired Macs, with nothing sent to the internet.
- **Comparable results**: a history on this Mac, and the conditions of each run (power source, heat and what else was
  busy), with a plain reason when a result drops. Comparing with other Macs uses the panel of phase 9.
- **Safe for the disk**: a temporary file of a stated size, only after checking free space, removed at the end.
- The same on the command line, and results export to CSV and JSON. The MCP server only reads past results.

## Phase 11: Confirmed on every Mac, and a home on the web (v1.0)

Fixtures and fixes from real Apple silicon Macs and from laptops, signed and notarized builds, and a website built from
the same Markdown as the repository, with a sitemap and a link checker.

## Ideas

- Fan control, off by default. It needs administrator rights and writing to the SMC, and probably a helper.
  [SECURITY.md](../SECURITY.md) promises none of these, so it needs a decision first.

## Limits to confirm

These readings have not been tried yet, and any that a Mac does not share is hidden. The least certain are network and
GPU per process, GPU engines and voltage per cell. Other users' processes stay partly hidden without administrator
rights, and the Wi-Fi network name needs the Location permission.
