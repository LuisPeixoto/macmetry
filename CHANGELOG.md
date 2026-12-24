# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.9.0] - 2026-12-24

Beyond one Mac.

### Added

- **Apps and startup**: installed apps and what they left, removing one to the Trash after a confirmation, and startup
  items, with your own agents turned off and on. Command line `apps installed` and `startup`.
- **My Macs**: paired Macs side by side over the local network, off by default, with a code both people confirm.
- **Export** to Prometheus, OpenTelemetry, CSV and JSON, and `macmetry serve`.

### Changed

- With *Keep running when the window closes* off, closing the window now quits macmetry.
- The settings are grouped as General, History, Network and privacy, Energy, Menu bar and AI assistants.

### Fixed

- A hard disk waking up to report its health no longer stops the readings for half a minute.

## [0.8.0] - 2026-12-24

At a glance.

### Added

- **At a glance** view, which previews and sets up the menu bar, desktop widgets and compact window.
- **Menu bar**: small charts, a battery reading, the order you choose and, optionally, one item per reading.
- **Desktop widgets** and a **compact window**, both off until you open them.
- **AppleScript** commands for the readings, a status sentence and asking to quit the heaviest app, for Shortcuts too.

### Changed

- The menu bar takes up to six readings instead of four.
- The popover shows what is slowing the Mac, bars instead of line charts, and the heaviest apps. Disk, network,
  temperature and power left it; the menu bar, widgets and compact window show them.
- While the popover is open macmetry reads every process, to add up what each app uses.

### Fixed

- With *Keep running when the window closes* off, the window can be opened again after closing it.
- With the language set to follow the system, the menu bar menu is in Portuguese on a Mac set to it.

## [0.7.0] - 2026-12-24

Network and peripherals.

### Added

- **Network by app**: what each app moves now, today and this month, and its open connections.
- **The connection**: link speed, router, DNS servers, VPN, and on Wi-Fi the signal, noise, channel and rate.
- **Latency** to your router and DNS server, off until you turn it on in Settings.
- **Peripherals** view: USB and Thunderbolt devices, a warning when a USB device runs slower than it says it can, and
  the batteries of accessories.
- **Command line** `network` and `devices`; **MCP** tools `network_usage` and `devices`, without addresses.

### Changed

- The history keeps each app's network bytes by day for 62 days, while the app memory is on.
- macmetry can now send something over the network, only the latency probe and only when you turn it on.

## [0.6.0] - 2026-12-24

Why is my Mac slow?

### Added

- **Why is it slow?**: a diagnosis in plain words that names the app, with the evidence beside what is usual on this Mac
  at that hour, actions, and a banner on the overview.
- **Timeline** of restarts, sleep, heat, the charger, alerts, app crashes, kernel panics and processor spikes, marked on
  a chart; click it to see who was heaviest.
- **Compare periods**: the last 1, 7 or 15 days beside the ones before.
- **Forecasts** for the startup disk, the battery and drive wear, shown only when the trend is clear.
- **Health report** as HTML, to print to PDF, without serial numbers, paths or addresses.
- **Alerts say who** is behind them, can be silenced for an hour, and can run one of your Shortcuts (off unless you
  choose one). Four new rules, all off: hotter than usual, an app far above its usual, memory that keeps growing, and
  something keeping the Mac awake on battery.
- **Command line** `why`, `events`, `compare` and `report`; **MCP** tools `diagnose` and `timeline`.
- The `temp.above_usual`, `apps.unusual`, `apps.memory_growth` and `apps.awake_on_battery` metrics.

### Changed

- The history now keeps a list of events for 30 days, cleared with the rest.

### Fixed

- Every view stays in reach in a short window.

## [0.5.0] - 2026-12-23

Deeper energy.

### Added

- **Energy in kWh** per day and per month, and its cost when you give a price in Settings. Where the Mac does not report
  the power of the whole machine, it counts the processor and graphics and says so.
- **Energy per app** (Apple silicon): a Power column in Processes, power and energy on the app page, and today's apps.
- **Battery**: a charge timeline, health over time, capacity in mAh, voltage per cell, time on battery, and drain with
  the screen on and asleep.
- **What keeps the Mac awake**: which app, what it holds and since when.
- **Command line** `energy` and `awake`; **MCP** tools `energy_usage` and `keeping_awake`, which leaves out the reason
  each program gave.
- The `power.parts`, `power.on_ac` and `display.on` metrics.

### Changed

- The Battery view is now **Energy and battery**, and also appears on desktop Macs that report power.
- Power history is kept 32 days instead of 30.

### Fixed

- A discrete AMD graphics card now counts in the GPU's power on Intel.
- Reading a history written by an earlier version no longer fails on a metric it does not have.
- Dates are written in the app's language, not the system's.
- The button that erases the remembered apps no longer says it erases disk scans.
- A chart point with nothing beside it is drawn, so a single day or a lone reading is seen.

### Known limits

- Energy per app is not available on Intel Macs.
- The battery and Apple silicon readings are not confirmed on hardware.

## [0.4.0] - 2026-12-23

Richer readings.

### Added

- **Processes** by app, as a tree or as a list, with peak memory, CPU time, time open, wakeups, Rosetta and who signed
  each program, and **quitting** an app or process after a confirmation.
- **The app page**: one app's CPU, memory and disk now, over 24 hours and over 30 days, and a notice when its memory
  only climbs.
- **App history**, on by default: the names of the heaviest apps once a minute, kept 30 days on this Mac. Turn it off or
  erase it in Settings.
- **CPU** heat map per core, time slowed by heat, busiest apps and wakeups. **Memory** compression, swapping, by app and
  growing apps. **GPU** engines, use by process and displays. **Disk** latency, queue, purgeable space, snapshots and
  writes per day and per app. **Sensors** voltages, session lowest and highest, and fan against temperature and load.
- Lowest, average, highest and direction beside live values.
- **Command line** `top --by-app`, new sorts and `apps history`; **MCP** tool `app_usage`.

### Changed

- New installs open in the **light theme**. If you never saved a setting, this applies to you too.
- The less essential cards of several screens are under **Details**.

### Known limits

- Time at each frequency is not shown yet.
- The Apple silicon readings are not confirmed on hardware.
- Wakeups can read 0 for everything on a Mac whose processor never goes idle.

## [0.3.0] - 2026-12-23

Is the disk healthy?

### Added

- **Drive health** in **Disk > Health**: a verdict with its reason for each drive, life used, spare, temperature, bytes
  written and errors, the raw attribute table, a daily history and a cautious lifetime estimate.
- **Alerts** for a drive predicted to fail (on), and for wear, spare and drive temperature (off).
- **Command line** `macmetry disk health` and the **MCP** tool `drive_health`, both without serial numbers.
- **App icons** beside processes in Processes and in disk Activity.
- Metrics `disk.failing_drives`, `disk.wear_pct`, `disk.spare_pct` and `temp.drive`.

### Changed

- The ring and block maps are drawn on a canvas, with a tooltip and keyboard focus.

### Known limits

- USB drives almost never report their health.
- SATA drives often leave life used and total written as "not reported".
- Drive health is not yet confirmed on Apple silicon hardware.

## [0.2.0] - 2026-12-23

What fills the disk, and who is using it.

### Added

- **A disk map** as rings, blocks or a tree, coloured by folder or by kind, with search, a list of each folder and a
  context menu (Finder, Quick Look, copy path).
- **Tables** that sort, filter, resize, hide columns, select several items and copy as CSV.
- **Largest files, old files, duplicates** (compared byte by byte), **cleanup suggestions** and **what grew** since the
  previous analysis.
- **Removing** to the Trash, or permanently after a second confirmation, with protected places that are never removed.
- **Disk activity**: which of your processes are reading and writing, under names that mean something, with their open
  files. A full trace of every read and write is available after the macOS password, for up to 10 minutes.
- **Command line:** `macmetry disk scan`, `largest`, `duplicates`, `cleanup`, `growth` and `activity`.
- **MCP:** six read-only disk tools, offered only with `macmetry mcp --allow-disk-paths`.

### Changed

- The Disk view is now five tabs; volumes, throughput and physical disks are under **Volumes**.

### Known limits

- APFS copies share space, so the files can add up to more than the volume uses.
- The full trace can miss events when the Mac is very busy.
- Unsigned builds may need Full Disk Access granted again after an update.
- Apple silicon is built and tested in CI but not yet confirmed by hand on real hardware.

## [0.1.0] - 2026-11-18

The first release.

### Added

- **A native app for macOS 13 or newer, on Intel and Apple silicon**, built with Rust and Tauri, with a frosted-glass window,
  dark and light themes, and English and Brazilian Portuguese.
- **Readings** for the system, CPU (per core and per cluster, load average, thermal pressure), memory (app, wired,
  compressed, cached, swap, pressure, paging), disks (volumes, throughput per physical disk), network (per interface,
  with the interface type), GPU (usage, memory, clocks, and temperature, power and fan where the driver reports them),
  temperatures and fans from the SMC, power (Intel package energy counters and the Apple silicon energy model), the
  HID temperature sensors of Apple silicon, battery, and processes.
- **Views** for the overview, CPU, memory, disk, network, GPU, sensors, battery, processes, history, alerts and settings,
  with `Cmd+1` to `Cmd+9` to switch. A part a Mac does not have is hidden.
- **A menu bar item** with up to four live numbers and a popover, and the option to keep running when the window
  closes or to hide the Dock icon.
- **A history in SQLite**: one-second readings for 24 hours and one-minute average, lowest and highest for 30 days,
  charted with ranges from 1 hour to 30 days, and exported to **CSV and JSON**.
- **Alerts** with a duration and a cooldown, six suggested rules (two on by default), and system notifications.
- **A command line**, `macmetry`: `info`, `snapshot`, `watch`, `top`, `sensors`, `battery`, `history`, `export`,
  `record`, `metrics` and `mcp`.
- **An MCP server** with read-only tools, prompts and resources. Network addresses are never sent to the assistant.
- Opt-in live tests and scripts to capture fixtures on other Macs (`tools/live-tests.sh`, `tools/capture-fixtures.sh`).

### Known limits

- The Apple silicon collectors read the same interfaces as Apple's own tools and are tested with fixtures, but were
  developed on an Intel Mac and are **not yet confirmed on real Apple silicon hardware**.
- The two battery fixtures are synthetic, because the development Mac has no battery.
- Only the current user's processes are visible without administrator rights.
- The release builds are not yet signed or notarized.

[Unreleased]: https://github.com/LuisPeixoto/macmetry/compare/v0.9.0...HEAD
[0.9.0]: https://github.com/LuisPeixoto/macmetry/releases/tag/v0.9.0
[0.8.0]: https://github.com/LuisPeixoto/macmetry/releases/tag/v0.8.0
[0.7.0]: https://github.com/LuisPeixoto/macmetry/releases/tag/v0.7.0
[0.6.0]: https://github.com/LuisPeixoto/macmetry/releases/tag/v0.6.0
[0.5.0]: https://github.com/LuisPeixoto/macmetry/releases/tag/v0.5.0
[0.4.0]: https://github.com/LuisPeixoto/macmetry/releases/tag/v0.4.0
[0.3.0]: https://github.com/LuisPeixoto/macmetry/releases/tag/v0.3.0
[0.2.0]: https://github.com/LuisPeixoto/macmetry/releases/tag/v0.2.0
[0.1.0]: https://github.com/LuisPeixoto/macmetry/releases/tag/v0.1.0
