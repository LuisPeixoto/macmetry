# Why is my Mac slow?

**Why is it slow?** answers in plain words: what stands out, which app is behind it, what you can do, and the readings
beside what is usual on your Mac. The overview shows a banner when there is something to say. In the terminal it is
`macmetry why`, and an assistant can use the `diagnose` [MCP tool](mcp-tools.md).

## What it looks at

| It says | When |
|---|---|
| Memory is short | macOS reports memory pressure |
| Memory is moving to the disk and back | many pages are being written out |
| The processor is busy | 80% or more over the last minutes, or half busy and twice what is usual |
| The Mac is slowing down to cool off | macOS reports heavy thermal pressure |
| The startup disk is almost full | under 10% free |
| A lot is being written | 100 MB/s or more |
| An app is far above its usual | three times what it usually holds or uses, and more than 1 GB or half a core |
| A drive is predicted to fail | the drive says so |

These are rules of thumb, not a measurement of slowness. The evidence is there so you can judge them. When nothing
matches, it says nothing seems to be slowing the Mac.

Nothing is quit on its own. **Quit app…** asks you first, as it does in [Processes](processes.md).

## What is usual

For each hour of the day, the usual value is the middle one of what was recorded at that hour on other days of the last
30. It takes **five days** of history at an hour before there is one; until then the app says it is still learning.
Today is left out, so what is happening now does not become its own normal.

Apps are compared only while *Settings > Remember what each app uses* is on. Only the heaviest apps of each minute are
kept, so an app's usual leans high, which errs towards saying nothing.

## Looking ahead

A forecast appears only when the recorded days line up clearly:

- **Startup disk full**: at least 7 days of free space falling steadily, at most a year away.
- **Battery under 80% health**: at least 30 days of health falling, at most five years away.
- **A drive's rated wear**: see [Drive health](drive-health.md).

Each assumes things go on as they have.

## The health report

**Save as HTML…** writes one page with this Mac's model, the diagnosis, the last seven days, the drives, the battery
and the forecasts. Open it in a browser and print it to make a PDF. It has no serial numbers, paths, addresses or
account names. It does name apps and drive models, so read it before you send it. `macmetry report -o report.html`
writes a shorter one in English.
