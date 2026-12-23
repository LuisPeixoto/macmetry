# Processes

**Processes** lists what is running, three ways: **by app** (an app's helpers added together under its name), as a
**tree** of parents and children, or as a flat **list**. Every column sorts, the list filters, and columns can be
shown, hidden and resized.

## Columns

| Column | What it is |
|---|---|
| CPU | Percent of **one core**, so 200% means two cores |
| Memory, Peak | The physical footprint now, as Activity Monitor shows it, and the most the process has held |
| CPU time, Open for | Processor time used since it started, and how long ago that was |
| Wakeups | Times per second it woke the processor from idle. A Mac whose processor never goes idle, such as a busy desktop, can show 0 for everything |
| Type | Native or Intel (Rosetta). Only on Apple silicon |
| Signature | The developer who signed the program, checked for the rows on screen |
| PID, User, Threads, Read, Write | Hidden until you ask for them |

Selecting a row shows the path, the parent, the signature and the disk traffic. Without administrator rights macOS
shows only your own processes.

## Quitting

The selected app or process can be asked to quit, after you confirm a list of what is affected. It is asked, not ended,
so it can save its work. If it is still open, **Force quit** appears and asks again, because unsaved work is lost.
macOS's own programs, Finder, the Dock, loginwindow, other users' processes and macmetry itself are refused. Only the
desktop app can do this: the command line and the MCP server only read. See [Security](../SECURITY.md).

The [app page](apps.md) shows one app over time.
