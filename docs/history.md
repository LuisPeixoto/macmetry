# History

macmetry can keep a history, so you can see what happened before you opened it. It is on by default and can be turned
off in **Settings**.

## What is kept

| Detail | For how long |
|---|---|
| One reading a second ("raw") | 24 hours |
| One-minute average, lowest and highest | 30 days (32 for power, so a whole month can be added up) |
| Each drive's health, once a day (see [Drive health](drive-health.md)) | 5 years |
| What the busiest apps used, in five-minute steps (see below) | 30 days |
| The battery's health, once a day | 5 years |
| When the Mac slept, and the charge before and after (laptops) | 32 days |

Each one-minute record holds the average, the lowest and the highest value, and how many readings it came from, so a
short spike is not lost when a long range is shown, and averages stay correct when minutes are combined.

History is written while macmetry runs, including from the menu bar with the window closed. `macmetry record` does the
same from a terminal, without the app.

A metric your Mac does not have is **empty** in the history, not zero.

## What each app used

Once a minute, the heaviest apps by CPU, memory and disk traffic are added to the history: their **name**, CPU, memory,
bytes read and written and, where the Mac counts it, energy. This is what answers "which app was writing so much yesterday?". It is on by default and
follows the history: turn it off in **Settings > Remember what each app uses** (the command line honours the same
switch), and **Forget** erases it. An app that started and ended within a minute, and other users' processes, are not
counted.

## The History view

Pick a range (1 hour to 30 days) and up to 8 measurements. Measurements in **different units get separate charts**, so
a chart never has two vertical scales. With one measurement, the faint band behind the line is its lowest and highest
value.

## Export

**CSV** and **JSON**, from the History view or `macmetry export`. The file is written only after you choose where to
save it. A measurement with no value at a time is an empty cell. See [Command line](cli.md).

## Where it lives

`~/Library/Application Support/macmetry/history.sqlite`. Set `MACMETRY_HOME` to use another folder. The command line
and the MCP server open it **read-only**, so they can never change it. **Settings > Delete the history** removes
everything.

What each app received and sent over the network is kept by day for 62 days, with the app's name.

The history holds numbers, timestamps and, unless turned off, the names of apps. It never holds paths, users, network
addresses or the reason a program gave to keep the Mac awake.
