<p align="center"><img src="docs/images/logo.svg" width="112" alt="macmetry"></p>

<h1 align="center">macmetry</h1>

<p align="center">
A fast, beautiful performance monitor for macOS, on Intel and Apple silicon.<br>
CPU, memory, disk, network, GPU, temperatures, fans, power, battery and processes, in one native app,
a command line and an MCP server.
</p>

<p align="center">
<a href="https://github.com/LuisPeixoto/macmetry/actions/workflows/ci.yml"><img src="https://github.com/LuisPeixoto/macmetry/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<img src="https://img.shields.io/badge/macOS-13%2B-black" alt="macOS 13 or newer">
<img src="https://img.shields.io/badge/Intel%20%2B%20Apple%20silicon-blue" alt="Intel and Apple silicon">
<a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license"></a>
</p>

<p align="center"><img src="docs/images/app-overview-real.png" alt="macmetry's overview, on an Intel Mac Pro" width="900"></p>

<p align="center"><sub>The real app, on an Intel Mac Pro with an AMD GPU.</sub></p>

## Highlights

- **Everything about your Mac in one place.** CPU (per core, per cluster), memory with pressure, disks, network per
  interface, GPU, temperatures, fans, power, battery and the busiest processes.
- **Energy and battery**: kWh per day and what it costs, the battery's past and drain, and what keeps the Mac awake
  ([guide](docs/energy.md)).
- **Processes by app or as a tree**, with who signed them, an [app page](docs/apps.md) over 30 days, and quitting with a
  confirmation.
- **No root, and no password** except for the one optional full disk trace. It reads what macOS shares with any program. Cards for hardware your Mac lacks are hidden,
  never shown as zero.
- **What fills your disk**: an interactive map (rings, blocks, tree), largest and old files, duplicates, cleanup
  suggestions and what grew, with removal to the Trash and protected places it never touches.
- **Is the disk healthy?** Wear, spare space, temperature, bytes written and errors of each drive that reports them,
  with a plain verdict and its reason.
- **Who is using your disk**, under names that mean something, and, with your password, every file being read or written.
- **[At a glance](docs/glance.md)**: a [menu bar](docs/menu-bar.md) with small charts in the order you like, a popover
  that says what is slowing the Mac, desktop widgets and a compact window. It keeps recording when the window is closed.
- **[Apps and startup](docs/apps-and-startup.md)**: remove an app with what it left, to the Trash, and turn off your
  own startup agents.
- **[My Macs](docs/my-macs.md)**: your paired Macs side by side on the local network, off by default.
- **[Export](docs/exporting.md)** to Prometheus, OpenTelemetry, CSV and JSON.
- **[AppleScript](docs/automation.md)**, and so Shortcuts: read the numbers, or ask to quit a heavy app.
- **A history** of the last 30 days, with the lowest and highest value of each moment so a short spike is never averaged
  away, and **CSV and JSON export**.
- **Why is my Mac slow?** A diagnosis in plain words that names the app, compares with what is usual on your Mac and
  says what you can do ([guide](docs/diagnosis.md)).
- **A timeline** of restarts, sleep, heat, crashes, alerts and processor spikes, with two periods side by side
  ([guide](docs/timeline.md)).
- **[Network](docs/network.md) by app**: what each one moves now, today and this month, its open connections, and how
  good your connection is.
- **[Peripherals](docs/peripherals.md)**: USB devices running slower than they could, and accessory batteries.
- **Alerts** that say who is behind them: a disk filling up or predicted to fail, a sensor too hot, memory pressure.
  They can run a Shortcut, if you choose one.
- **A command line** (`macmetry snapshot`, `watch`, `top`, `history`, `export`...) and an **MCP server** so an AI
  assistant can answer "why is my Mac slow?" from real readings. Every MCP tool only reads.
- **Private.** Everything stays on your Mac. No accounts, no tracking and no network connections, except a latency
  probe to your own router and DNS server that stays off until you turn it on.
- **English and Brazilian Portuguese**, light by default, dark if you choose.

## Screenshots

The screenshots below use the app's built-in demo data (a simulated Apple silicon laptop, and an Intel Mac Pro for the
processes), so you can see every card. They are not readings of a real Mac.

| | |
|---|---|
| ![CPU](docs/images/demo-cpu.png) <br> **CPU**, with performance and efficiency cores | ![Memory](docs/images/demo-memory.png) <br> **Memory**, with where it goes and the pressure |
| ![Sensors](docs/images/demo-sensors.png) <br> **Sensors**, fans and power by part | ![Processes](docs/images/demo-processes.png) <br> **Processes**, sortable and searchable |
| ![History](docs/images/demo-history.png) <br> **History**, up to 30 days | ![Alerts](docs/images/demo-alerts.png) <br> **Alerts** |

The disk view (also demo data):

<p align="center"><img src="docs/images/demo-disk-map.png" alt="The disk map as rings, beside the list of the opened folder" width="760"></p>

| | |
|---|---|
| ![Largest files](docs/images/demo-disk-files.png) <br> **Files**, in sortable and resizable tables | ![Disk activity](docs/images/demo-disk-activity.png) <br> **Activity**, who is reading and writing |
| ![Drive health](docs/images/demo-disk-health.png) <br> **Health**, what each drive says about itself | |

| | |
|---|---|
| ![Network](docs/images/demo-network.png) <br> **Network**, by app | ![Peripherals](docs/images/demo-peripherals.png) <br> **Peripherals**, and what runs slow |

| | |
|---|---|
| ![At a glance](docs/images/demo-glance.png) <br> **At a glance**, menu bar, widgets and compact window | ![Popover](docs/images/demo-popover.png) <br> **Popover**, what is slowing the Mac |
| ![Apps and startup](docs/images/demo-apps.png) <br> **Apps and startup** | ![My Macs](docs/images/demo-my-macs.png) <br> **My Macs**, paired on your network |
| ![Overview](docs/images/demo-overview.png) <br> **Overview**, with the range of each reading | ![App page](docs/images/demo-app.png) <br> **App page**, one app over time |
| ![Energy and battery](docs/images/demo-energy.png) <br> **Energy and battery**, kWh, cost and what keeps the Mac awake | |
| ![Why is my Mac slow?](docs/images/demo-diagnosis.png) <br> **Why is it slow?**, with the evidence | ![Timeline](docs/images/demo-timeline.png) <br> **Timeline**, and two periods side by side |

## Install

Download the `.dmg` for your Mac from the [latest release](https://github.com/LuisPeixoto/macmetry/releases/latest)
(`aarch64` is Apple silicon, `x64` is Intel). The build is not signed with an Apple Developer ID yet, so open it with
right-click > **Open**, or run `xattr -dr com.apple.quarantine /Applications/macmetry.app` once. See
[Getting started](docs/getting-started.md).

## Quick start

```bash
macmetry info                                  # what Mac is this
macmetry snapshot                              # everything, once
macmetry watch                                 # a live view in the terminal
macmetry top --sort memory --limit 10          # the busiest processes
macmetry network --apps                        # the connection, and who is using it
macmetry devices                               # USB and Thunderbolt, and what is on a slow port
macmetry history --metric cpu.total --since 6h # a chart from the recorded history
macmetry export --metric cpu.total --metric temp.max --from -6h -o heat.csv
macmetry mcp                                   # an MCP server for an AI assistant
```

## What each Mac can report

| | Intel | Apple silicon |
|---|---|---|
| CPU, memory, disk, network, processes | yes | yes |
| Temperatures and fans | yes (SMC) | yes (SMC and HID sensors) |
| CPU power | yes (package energy counters) | yes (energy model: CPU, GPU, Neural Engine, memory) |
| CPU frequency | nominal | measured |
| GPU usage and memory | yes | yes |
| Battery | laptops | laptops |
| Energy per app | no | not yet confirmed |
| Drive health | internal NVMe and SATA | not yet confirmed |

See [Sensors, power and what each Mac can report](docs/sensors.md). **The Apple silicon collectors are tested with
fixtures and need confirmation on real hardware**: reports are welcome.

## Documentation

| | |
|---|---|
| [Getting started](docs/getting-started.md) | Install, first run, build from source |
| [Why is my Mac slow?](docs/diagnosis.md) | The diagnosis, what is usual, forecasts and the health report |
| [Timeline](docs/timeline.md) | What happened, and comparing periods |
| [Network](docs/network.md) | The connection, use by app and the optional latency probe |
| [Peripherals](docs/peripherals.md) | Devices, slow ports and accessory batteries |
| [Metrics](docs/metrics.md) | What every number means |
| [Energy and battery](docs/energy.md) | kWh, cost, battery history and what keeps the Mac awake |
| [Processes](docs/processes.md), [the app page](docs/apps.md) | Columns, grouping, quitting and one app over time |
| [Sensors, power and what each Mac can report](docs/sensors.md) | Where readings come from, and why a card may be missing |
| [History](docs/history.md) | What is kept, for how long, and export |
| [Disk map and cleanup](docs/disk-map.md) | What fills the disk, and removing it safely |
| [Drive health](docs/drive-health.md) | The verdict, what is read and the estimate |
| [Disk activity](docs/disk-activity.md) | Who is reading and writing, and the full trace |
| [Alerts](docs/alerts.md) | Rules, the suggested alerts and notifications |
| [The menu bar](docs/menu-bar.md) | The item, the popover and living in the menu bar |
| [At a glance](docs/glance.md) | Desktop widgets and the compact window |
| [Shortcuts and AppleScript](docs/automation.md) | Commands, recipes and permission |
| [Apps and startup](docs/apps-and-startup.md) | Removing apps and what opens with the Mac |
| [My Macs](docs/my-macs.md) | Pairing and what a paired Mac sees |
| [Exporting](docs/exporting.md) | Prometheus, OpenTelemetry, CSV and JSON |
| [Command line](docs/cli.md) | Every command and option |
| [MCP server](docs/mcp.md), [tools](docs/mcp-tools.md) | Use macmetry from an AI assistant |
| [Architecture](docs/architecture.md) | The crates, the sampler and the design rules |
| [Design](docs/design.md) | The principles, colours and charts |
| [Distribution](docs/distribution.md) | Releases and signing |
| [Troubleshooting](docs/troubleshooting.md) | Symptom, cause, fix |
| [Roadmap](docs/roadmap.md) | What is next |
| [Security](SECURITY.md) | What macmetry reads, writes and never does |

## Project layout

```
crates/macmetry-core    data model, rates, alert rules, exports (no platform code)
crates/macmetry-sys     the collectors for macOS
crates/macmetry-store   the SQLite history
crates/macmetry-disk    the disk analysis and safe removal
crates/macmetry-mcp     the MCP server
crates/macmetry-cli     the `macmetry` command
apps/desktop            Tauri 2 shell and the Svelte 5 interface
tools/                  scripts that need a real Mac
```

## Contributing

Bug reports, fixtures from other Macs, translations and pull requests are welcome. Start with
[CONTRIBUTING.md](CONTRIBUTING.md). If you have an Apple silicon Mac, running `tools/live-tests.sh` and sharing the
result is the single most useful thing you can do.

## License

[MIT](LICENSE)
