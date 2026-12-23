# The app page

One app, with its helpers added together: CPU and memory now, what it read and wrote today, its processes, and its CPU,
memory and disk traffic over the last 24 hours or 30 days. Open it from **Processes**, **Memory** or **Disk**.

The past comes from the [history](history.md#what-each-app-used): once a minute, the heaviest apps only. A gap means
nothing was recorded for the app, not that it used nothing. If an app's memory only climbed for an hour or more, by at
least 256 MB, the page says so. That is a hint of a leak, not proof.

In a terminal, `macmetry apps history` prints the totals, and `--app Safari` one app over time.
