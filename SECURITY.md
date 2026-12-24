# Security policy

macmetry reads system metrics, process information, sensor values and, when you ask for a disk analysis, the names and
sizes of your files. It sends nothing anywhere unless you turn it on: a latency probe, readings for Macs you paired, and
exports to your own monitoring. All of them start off.

## Supported versions

Only the latest release receives security fixes while the project is below 1.0.

## Reporting a vulnerability

**Please do not open a public issue.** Use GitHub's private reporting:

<https://github.com/LuisPeixoto/macmetry/security/advisories/new>

Include, where possible, a description and the impact, steps to reproduce, and the affected versions and macOS
versions. You will get an acknowledgement as soon as the maintainer can review it.

## What is in scope

- Anything that writes to hardware or system state (macmetry only reads sensors)
- Removing anything the person did not confirm, or anything listed as protected
- Quitting anything without a click in macmetry's confirmation
- Running anything as administrator other than the trace described below
- Network access the app was not documented to have (only what is described below, when turned on)
- Pairing without both confirmations, or a paired Mac learning more than the totals listed below
- Data written outside the app's own data folder, or without an explicit user action
- Crashes or unbounded memory use caused by hostile input in parsers and in the MCP server

## Design notes

What macmetry does with your data and your Mac, feature by feature.

**Reading the system.** All readings come from system interfaces any program can use without administrator rights:
kernel counters, the I/O Registry, the power assertions, the drives' health pages, the SMC and three private frameworks (IOReport, the HID event system and
NetworkStatistics). The private
ones are loaded with `dlopen` at run time, so a macOS update that changes them only hides the cards that depend on
them. macmetry never installs a helper. Only one feature needs administrator rights, the full disk trace below.

**Programs macmetry runs.** To list displays and Bluetooth batteries it runs `/usr/sbin/system_profiler` (the desktop
app only while that screen is open; `macmetry devices` and the MCP `devices` tool when asked), and to list local
snapshots `/usr/bin/tmutil` while its screen is open, both with fixed arguments. It runs `/usr/bin/shortcuts` only
as described under *Shortcuts* below. To name who signed a program it asks
macOS (the Security framework) to check the signature of the processes on screen.

**Drive health.** The drives are asked for their SMART or NVMe health pages through the plug-ins macOS ships, without
administrator rights. The code declares only the read calls. Serial numbers are used in memory to tell drives apart and
are never stored, shown or sent.

**The full disk trace.** *Disk > Activity > See everything* runs `/usr/bin/fs_usage` as administrator through the
password window of macOS itself (`osascript ... with administrator privileges`), so macmetry never sees the password.
The command has fixed arguments; the only variable part is the path of a socket macmetry creates, which is refused if it
holds any character outside a short list. The output is piped by `nc` to that socket, root writes no file, and the app
accepts the connection only from a root peer. The trace ends on Stop, on leaving the tab, when nothing reads it for 10
seconds, on quit, and after 10 minutes. File names are shown and dropped, never stored. A program already running as you could, in that moment, take the
socket's place and receive the names being traced, those of other users' processes included.

**Removing files.** Only the desktop app removes anything, after you confirm a list. The confirmation is a random,
single-use token that expires in 5 minutes and is bound to those exact items. Each item is checked again by device and
inode, and files also by modification time (a folder is removed with whatever it then holds), then moved to the Trash or, after a second confirmation, deleted. Protected places are
recognised by file identity, not by their spelling, and symbolic links are never followed. A program running as you that
swaps folders in the instant between the check and the removal is not defended against: it could already remove your
files itself.

**The SMC is read-only.** Only three commands are ever sent to the System Management Controller: read a key, read a
key's type, and list keys. The write command is not in the code (`crates/macmetry-sys/src/smc.rs`), so macmetry cannot
change a fan speed or anything else.

**Foreign function calls.** Raw system calls are confined to a few modules (`sysctl`, `cf`, `iokit`, `smc`, `ioreport`,
`hid`, and a few more) and every `unsafe` block carries a `SAFETY` comment, enforced by Clippy. CoreFoundation trees are
converted with depth and size limits, and registry and routing-socket parsers skip anything truncated or impossible
instead of trusting it.

**Shortcuts.** An alert rule can name one of your Shortcuts; none does by default. The desktop app then runs
`/usr/bin/shortcuts run <name>` when the alert fires, without asking again, and when you press its button. There is no
shell; the name has to be one `shortcuts list` gives back and cannot start with a dash; nothing is fed to it; it is
stopped after 60 seconds. A Shortcut can do whatever you made it do. A program running as you that edits macmetry's
`settings.json` could name one of your Shortcuts there, though it could also run it itself. The command line and the
MCP server cannot.

**Crash reports.** To list crashes and kernel panics macmetry reads, in `DiagnosticReports` of your account and of the
system, each report's date and its first line (at most 4 KB), which holds the kind and the program's name. Links are
not followed. The rest of a report, which can hold paths and fragments of memory, is never read.

**The health report.** Written only where you choose, as HTML with everything escaped and a policy that lets the page
load and run nothing. It leaves out serial numbers, paths, addresses and account names, and does name apps and drive
models.

**Network.** As installed, macmetry opens no port and makes no network connection. Four things use the network, each
off until you turn it on:

- *Time the router and the DNS server*: while the network view is open, one ICMP echo to the router and one DNS
  question for the root's name servers to the DNS server the Mac already uses, every 10 seconds (the next server if
  one does not answer; three at most). With a public DNS server the question leaves your network.
- *My Macs*, described below.
- *Prometheus page*, described below.
- *Send to OpenTelemetry*, described below.

The command line connects nowhere and listens only with `macmetry serve`. The MCP server does neither. The content
security policy of the interface still allows only the local IPC channel. There is no update check, no analytics and no
crash reporting.

**Network use by app.** What each app received and sent is read from NetworkStatistics, which tells any program this
without administrator rights. Only names and byte counts are kept, by day, for 62 days, while *Remember what each app
uses* is on. The addresses an app is connected to are read only when you open that app in the view, shown, and dropped.
The name of the Wi-Fi network is not read, so macmetry never asks for your location.

**USB devices.** Names and speeds come from the I/O Registry. To know what a device supports, macmetry sends it the
standard `GET_DESCRIPTOR` request for its Binary device Object Store, without opening it; nothing is written. What a
device says is untrusted: the parser is bounds-checked and names are stripped of control and direction characters.
Serial numbers are not read.

**What each app uses.** While *Settings > Remember what each app uses* is on (it is by default, with the history),
macmetry reads the processes once a minute and keeps, for 30 days, the **names** of the heaviest apps with their CPU,
memory, disk bytes and, where the Mac counts it, energy, in five-minute slots. It never stores paths, arguments, users or files. It stays on this Mac; turn
it off, or use *Forget* to erase what was kept.

**What keeps the Mac awake.** macOS lists, to any program, who is holding off sleep and the reason each one gave. A
reason can name a document or a site: the app and `macmetry awake` show it, it is never stored, and the MCP server
leaves it out.

**Quitting processes.** The desktop app can ask an app or process you select to quit, after you confirm; the command
line and the MCP server cannot. The confirmation is a single-use token, valid for one minute and tied to each process's
id and start time, which are checked again before anything is signalled. It refuses macOS's own programs, Finder, Dock,
loginwindow, pid 1, other users' processes and macmetry itself. *Force quit* is offered only for what was first asked to
quit, and asks again. The limit of this: the confirmation is drawn by the app's own window, so it protects against
mistakes and reused process ids, not against code already running inside that window.

**Scripts.** While the desktop app runs, AppleScript can read its readings and one status sentence, which may name
apps. macOS decides which programs may send these commands and asks you; **any program you allow under Automation can
read them**. The only command that acts, `ask to quit heaviest app`, opens the confirmation described above in the
window and returns. It takes no name or process id, cannot force or confirm, and one question waits at a time. A program
could open that question to get you to click it, so read the name in it.

**My Macs.** While on, the desktop app listens on port 47651 (another if taken) on every interface and announces
itself with Bonjour as the name you gave it, with the first 16 characters of its public key. Anyone on the network can
see that announcement. The channel is Noise `XX` (25519, ChaCha20-Poly1305, BLAKE2s). Pairing is accepted only for two
minutes after you press Pair, one at a time, and only kept when both sides confirm the same six digits; the digits come
from the channel and a committed random number from each side, so an attacker in the middle gets one chance in a million
per attempt. A connection from a key that was not paired is closed without an answer. A paired Mac receives: the name,
chip, macOS version, processor, memory and disk percentages, temperature, today's energy, drive health and the number
of active alerts. There is no message that asks a Mac to act. What another Mac sends is bounded, cleaned of control and
direction characters and shown as text. At most 8 connections are served at once; a program on your network can still
keep them busy and delay your own Macs.

**Prometheus page.** By default bound to `127.0.0.1`, and it answers only requests that ask for `localhost` or a
loopback address, so a web page cannot reach it through a name of its own. Open to the network it requires a token of
32 random bytes (the command line: at least 16 characters you choose, from the environment). It is not encrypted.
It serves numbers and, in `macmetry_info`, the Mac's model, macOS version and the name set for My Macs.

**OpenTelemetry.** One POST a minute to the address you typed, over HTTPS unless it is this Mac; no redirects, no
proxy. The body holds the numbers, the model, the macOS version and the name set for My Macs.

**Removing an app.** The desktop app can move an app and what it left in your Library to the Trash, after you confirm the
list. It uses the same confirmation as removing files, with one addition: that single plan may take the exact leftovers
of the chosen app out of your Library, and can only move them to the Trash. Leftovers are matched by the exact bundle
identifier or name, read again by the app (the interface only says which), and never taken from the system's `/Library`.
Apple's apps, macmetry and apps that are running are refused.

**Startup items.** Only your own launch agents can be turned off or on, with `/bin/launchctl` and fixed arguments; the
label is checked against the agents actually there. To list login items macmetry reads macOS's record of background
items, which any program of yours can read.

**What is stored.** Where the widgets and compact window were left (`windows.json`), the keys and names of paired Macs (`fleet.json`) and
the exporters' token and header (`exporters.json`), both readable only by you, a history database (numbers, timestamps, on laptops when the Mac slept and, unless turned off, app
names with their network bytes by day; never network addresses) and a
`settings.json`, and, after a disk analysis, `scans.sqlite` with the paths and sizes of large folders (it can be turned
off and erased in Settings), all in `~/Library/Application Support/macmetry`, or in `$MACMETRY_HOME`. The settings file is written
to a temporary file and renamed, so a crash cannot leave half a file, and a damaged file falls back to the defaults.

**Files macmetry writes.** Only those above, and an export **after you choose where to save it**. An export from the
command line never replaces an existing file unless `--force` is given.

**The command line and the MCP server** open the history read-only. The MCP server offers only read-only tools, marks
each as such (a test fails otherwise), offers tools that return file paths **only when started with `--allow-disk-paths`** and never one that removes, **removes network addresses** from
every snapshot, and the paths of executables, before an assistant sees it, tells it nothing of your router, DNS
servers, VPN name or destinations, and bounds everything: watches (4 at once, a size cap, and a stop after 5
minutes unread or 1 hour), history points, and the size of a reply. Prompt arguments that end up inside a plan are
validated so free text cannot be slipped in as an instruction.

**Alerts and notifications** are local. The alert engine reads your own measurements and decides; nothing leaves the Mac.

**Process names** can be personal. They are shown in the app and the command line, and they are included in what the MCP
server sends to an assistant you connect, which is why `snapshot` lets you ask for sections without processes. The
names of devices and accessories, which can contain a person's name, are sent when the assistant asks for `devices`.

**Unsigned builds.** Until releases are signed and notarized, verify a download against `SHA256SUMS`.
