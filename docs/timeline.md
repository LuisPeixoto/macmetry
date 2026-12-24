# Timeline

**Timeline** puts what happened to your Mac in one list and marks it on a chart of the processor, the memory or the
hottest sensor, over 24 hours, 7 days or 30. Click the chart to see which apps were heaviest then. In the terminal it
is `macmetry events --since 7d`, and an assistant can use the `timeline` [MCP tool](mcp-tools.md).

## What is in it

| Type | Where it comes from |
|---|---|
| Restart | the Mac's boot time, when it is later than everything recorded before |
| Woke | a gap the clock kept counting through |
| Heat | macOS reporting heavy thermal pressure, and it ending |
| Charger | plugged in or unplugged |
| Alert | an alert firing and clearing |
| Spike | the processor averaging 70% or more for a minute, above what is usual at that hour |
| Crash, kernel panic | macOS's diagnostic reports |

Events are kept for 30 days and go when you clear the history. They are noted while the app or `macmetry record` runs:
what happened while neither did is missing, except sleep, restarts and crash reports.

For crashes, macmetry reads a report's date and its first line, which says what kind it is and the program's name.
The rest of a report is never read. Reports in the system's folder show up only for administrator accounts, and macOS
deletes old ones.

Who was heaviest comes from the record of [what each app uses](apps.md), in five-minute slots: with it off, events have
no names.

## Comparing periods

**Compare periods** puts the last 1, 7 or 15 days beside the same stretch before them: average processor, memory and
power, battery drain with the screen on, crashes and kernel panics. Each average covers only the time that was
recorded, and a measure your Mac does not report is left out. `macmetry compare --days 7` shows the same.
