# Network

The **Network** view shows the connection, what moves over it and which app is behind it.

## What you see

- **Now**: download and upload, with the highest of today, and the last hour on a chart.
- **The connection**: interface, link speed, router, DNS servers and whether a VPN is on. On Wi-Fi also the signal,
  noise, channel and rate. The network's name is left out: macOS only gives it to a program that may know where the Mac
  is, and macmetry does not ask for that.
- **By app**: what each app moves now, today and this month, and how many connections it has open. Click an app to see
  those connections. Their addresses are read then, and never kept.

A VPN counts as on when a tunnel interface has an address or DNS servers of its own. macOS keeps a few tunnel
interfaces for itself, which do not count.

## The history of each app

While **Settings > Remember what each app uses** is on (it is, by default, with the history), the app or
`macmetry record` adds up once a minute what each app received and sent, and keeps it by day for 62 days: names and
bytes, never addresses. **Forget** erases it. "Today" and "this month" only count what was recorded, and the view says
since when.

## Latency, off until you turn it on

**Settings > Network > Time the router and the DNS server** makes the view send, every 10 seconds and only while it is
open, one echo to your router and one question (the name servers of the root) to the DNS server this Mac already uses.
It is the only thing macmetry sends over a network. No server is chosen by macmetry. If your DNS server is a public
one, the question leaves your home network. A router or server that does not answer shows "no answer". The command line
and the MCP server never do this.

## What it can miss

- Traffic a system program does for an app, such as name lookups by `mDNSResponder`, appears under that program.
- A connection that opens and closes between two readings can be missed, so the sum of the apps can be lower than the
  traffic of the interface.
- The per-app numbers come from a private framework of macOS (NetworkStatistics). If an update changes it, the card is
  hidden and the rest of the view keeps working.

In the terminal: `macmetry network --apps`. For an assistant: the `network_usage` [MCP tool](mcp-tools.md).
