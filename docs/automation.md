# Shortcuts and AppleScript

Scripts can read macmetry's numbers while it is running, and ask it to quit a heavy app. The first time a program
sends macmetry a command, macOS may ask you to allow it; you can take that back in **System Settings > Privacy &
Security > Automation**.

## Commands

```applescript
tell application "macmetry" to cpu usage
```

| Command | Answers |
|---|---|
| `cpu usage` | processor use, percent |
| `memory usage` | memory in use, percent |
| `temperature` | processor temperature, or the hottest sensor, in °C |
| `power` | what the processor draws, watts |
| `battery level` | charge, percent |
| `free disk space` | free space on the startup disk, bytes |
| `status` | how the Mac is doing, in a sentence or two, in the app's language |
| `ask to quit heaviest app` | `true` when the question opened, `false` when one is already open |

A reading your Mac does not report answers `missing value`:

```applescript
tell application "macmetry"
    set charge to battery level
    if charge is missing value then return "no battery"
    return charge
end tell
```

`status` names apps when the diagnosis points at one. It says no paths, addresses or serial numbers.

## Quitting

`ask to quit heaviest app` brings macmetry forward with the usual confirmation for the app using the processor most,
and returns at once. It takes no name or process number, cannot force, and quits nothing by itself: only your click in
the window does. The command line and the [MCP server](mcp.md) cannot quit anything.

## In the Shortcuts app

macmetry has no actions of its own there. Add **Run AppleScript** and use one of the commands:

- *How is my Mac?* — run `tell application "macmetry" to status`, then add **Speak Text** or **Show Result**.
- *Quit a heavy app* — run `tell application "macmetry" to ask to quit heaviest app`, then confirm in macmetry.

The other way round, an [alert](alerts.md) can run one of your Shortcuts.
