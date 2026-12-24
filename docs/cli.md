# Command line

`macmetry` is one binary with the same readings as the app. Arguments are checked before anything is measured, so a
mistake fails at once with a sentence that says what to change.

```
macmetry <command> [options]
```

| Command | What it does |
|---|---|
| `info` | The model, chip, cores, memory and macOS |
| `snapshot` | Measure everything once and print it |
| `watch` | A live view that refreshes in place; `Ctrl-C` leaves |
| `top` | The busiest processes |
| `sensors` | Temperatures and fans |
| `battery` | Charge, health, capacity, cycles, cells and power |
| `energy` | kWh per day and its cost, from the history |
| `awake` | What keeps the Mac or its display awake |
| `network` | The [connection](network.md); `--apps` adds what each app moves |
| `devices` | [USB and Thunderbolt devices](peripherals.md), slow ports and accessory batteries |
| `why` | Why the Mac may be slow now, with the evidence |
| `events` | What happened: restarts, sleeps, heat, alerts, crashes, spikes |
| `compare` | The last days beside the ones before |
| `report` | A health report as an HTML page |
| `history` | A chart of one metric from the recorded history |
| `export` | Write recorded history to a CSV or JSON file |
| `record` | Record the history from the terminal, without the app |
| `metrics` | List the metric keys |
| `apps` | What apps used over time, from the history |
| `disk` | What fills the disk and who is using it (see below) |
| `apps installed`, `startup` | [Installed apps and what opens with the Mac](apps-and-startup.md), read only |
| `serve` | A [Prometheus page](exporting.md) without the app |
| `mcp` | Start the [MCP server](mcp.md) on standard input and output |

Most commands take `--json`, which prints the same data machine-readably.

## snapshot

```bash
macmetry snapshot                       # human readable
macmetry snapshot --json --processes 10 # everything, as JSON
```

| Option | Default | |
|---|---|---|
| `--wait-ms` | 1000 | How long to measure first (200 to 10000). Rates need a little time to mean anything. |
| `--processes` | 5 | How many of the busiest processes to include (0 to 200) |

`--json` prints `{ "system": ..., "capabilities": ..., "snapshot": ... }`. `capabilities` says what this Mac can report.

## watch

`macmetry watch --interval 2` redraws every 2 seconds (0.5 to 60). `--count 10` stops after ten refreshes, which is
handy in scripts. Piped to a file, it appends instead of redrawing.

## top

```bash
macmetry top --sort memory --limit 20
macmetry top --filter chrome
```

`--sort` is `cpu`, `memory`, `disk-read`, `disk-write`, `wakeups`, `threads`, `cpu-time` or `name`. `--by-app` adds each
app's processes together. CPU is a percentage of one core. Only your own
processes are visible without administrator rights.

## apps

```bash
macmetry apps history                          # each app's totals over 24 hours
macmetry apps history --since 7d --app Safari  # one app over time
```

Reads the [history](history.md#what-each-app-used), so the app or `record` must have been running.

## energy and awake

```bash
macmetry energy              # the last 7 days, in kWh
macmetry energy --days 31
macmetry awake               # apps holding off sleep, and their reasons
```

`energy` reads the history, and costs the days when a price was set in the app. See [Energy and battery](energy.md).
`top` shows a `POWER` column and `apps history` an `ENERGY` column where the Mac counts them for each process.

## why, events, compare and report

```sh
macmetry why                        # what may be slowing the Mac, and the evidence
macmetry events --since 7d          # what happened
macmetry compare --days 7           # the last week beside the one before
macmetry report -o report.html      # add --force to replace a file
```

`why`, `events` and `compare` take `--json`. See [Why is my Mac slow?](diagnosis.md) and [Timeline](timeline.md).

## disk

`disk health` is described in [Drive health](drive-health.md).

Read-only: nothing is ever removed from the command line.

```bash
macmetry disk health                      # the verdict on each drive
macmetry disk scan                        # the biggest things on the startup disk
macmetry disk scan ~/Downloads --limit 10
macmetry disk largest ~ --min-mb 500 --older-than 365 --type video
macmetry disk duplicates ~/Pictures --min-mb 5
macmetry disk cleanup                     # what could be removed, and how it comes back
macmetry disk growth                      # what grew between the last two scans of /
macmetry disk activity --seconds 5        # your processes reading and writing
```

`disk growth` compares the analyses the app remembered; the `disk` commands write nothing. All take `--json`.

## history and record

`history` charts one metric in the terminal:

```bash
macmetry history --metric cpu.total --since 6h --points 80
```

`--since` takes `30s`, `15m`, `6h` or `7d` (up to 31 days). The history exists only if the app, or `macmetry record`,
was running:

```bash
macmetry record --interval 5     # Ctrl-C to stop
```

## export

```bash
macmetry export --metric cpu.total --metric temp.max --from -6h -o cpu-and-heat.csv
macmetry export --metric net.rx_bps --format json --from 2024-02-29T10:00:00Z --to 2024-02-29T12:00:00Z
```

| Option | |
|---|---|
| `--metric` | A key from `macmetry metrics`. Repeat it for several. |
| `--from`, `--to` | `-6h` (six hours ago), `now`, or an RFC 3339 time such as `2024-02-29T10:00:00Z` or `...+02:00` |
| `--format` | `csv` (default) or `json` |
| `--range` | Add the lowest and highest of each point to the CSV |
| `--points` | At most this many points (2 to 10000, default 1000) |
| `-o, --output` | The file to write; the terminal when omitted |
| `--force` | Replace the file if it exists. Without it an existing file is never overwritten. |

The CSV has `timestamp` (UTC), `timestamp_ms` and one column per metric. A value that was not available is an empty
cell.

## Data folder

The history, the settings and the earlier disk analyses (`scans.sqlite`) go to `~/Library/Application Support/macmetry`. Set `MACMETRY_HOME` to use another folder.
The commands that read the history open it read-only.
