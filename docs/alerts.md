# Alerts

An alert tells you when something needs attention: "the startup disk has under 10% free", "a sensor is above 95 °C".

## A rule

A rule watches one measurement:

- **When**: above or below a threshold, or, for memory and thermal pressure, when a level is reached.
- **For at least**: how long the condition must hold before the alert fires (0 seconds to 30 minutes), so a spike does
  not.
- **Stay quiet afterwards for**: after it fires, the same rule is silent for this long (1 minute to a day).

An alert fires once when the condition has held long enough, and is marked resolved when it clears. A measurement your
Mac does not have never fires an alert: a desktop does not get a "battery below 15%" alert.

## The suggested alerts

Only those that protect your Mac and your data start on:

| Alert | Default |
|---|---|
| Startup disk almost full | below 10% free, for 1 minute, **on** |
| Very hot sensor | above 95 °C, for 30 seconds, **on** |
| CPU busy for a while | above 90%, for 2 minutes, off |
| Memory pressure is critical | critical level, for 30 seconds, off |
| The Mac is slowing down to cool off | heavy thermal pressure, for 30 seconds, off |
| Battery is low | below 15%, off |
| A drive may fail | a drive is graded Replace soon, **on** |
| A drive is wearing out | above 80% of its rated life, off |
| A drive's spare is low | below 20%, off |
| A drive is hot | above 70 °C, for 5 minutes, off |
| Hotter than usual | the hottest sensor 15 °C above its usual, for 5 minutes, off |
| An app is far above its usual | for 5 minutes, off |
| An app's memory keeps growing | by more than 2 GB over six hours, off |
| Something keeps the Mac awake on battery | an app holds off sleep, for 10 minutes, off |

The last four compare with [what is usual](diagnosis.md#what-is-usual) or with what each app used, so they need that
history. Only the desktop app checks them.

Drives are read every half hour, so these can take that long to fire. See [Drive health](drive-health.md). If you
already had settings when these were added, they were appended to your rules once.

**Alerts > Restore the suggested alerts** brings these back.

## Who, and what you can do

When one app stands out, the notification and the alert name it, from what each app used in the last minute. While an
alert is on, **Alerts** offers to quit that app (you confirm first), to silence the rule for an hour, and to run its
Shortcut. A silence lasts until the hour is up or macmetry is quit. Past alerts are listed while history is recorded.

## Running a Shortcut

A rule can name one of your Shortcuts, chosen under **Edit**. None does until you choose one. It then **runs by itself
each time the alert fires**, at most once per "stay quiet afterwards" period, without asking. macmetry runs only
`/usr/bin/shortcuts` with the name, which must be in your list, feeds it nothing, and stops it after 60 seconds. What
the Shortcut does is up to the Shortcut. The command line and the MCP server can neither set one nor run one.

## Notifications

When an alert fires macmetry shows a system notification. Turn this off in **Alerts** to keep alerts on screen only.
macOS may ask for permission the first time. Notifications are local: nothing is sent anywhere.

## How it works

The engine is a small state machine driven by each reading's own timestamp. Editing a rule keeps an active alert
active, so changing a threshold does not send a second notification for the same problem. Rules live in
`settings.json` in the data folder.
