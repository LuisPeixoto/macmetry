# Energy and battery

The **Energy and battery** screen shows what the Mac draws, what that adds up to, how the battery is doing and what
keeps the Mac from sleeping. It appears on every Mac with a battery or a power reading. What a Mac does not report is
left out.

## Energy in kWh

macmetry adds up the power it recorded, minute by minute, for each day in your time zone. It needs the
[history](history.md): time when neither the app nor `macmetry record` was running is **missing**, not zero.

A day is counted from one of two things, never a mix:

| Counted from | When | What it leaves out |
|---|---|---|
| The power of the whole Mac (`power.system`) | the Mac reports it for nearly all the minutes | nothing the Mac itself counts |
| The parts that report theirs (`power.parts`): processor, graphics, and on Apple silicon the Neural Engine and memory | otherwise | displays, drives, the power supply and everything else |

The screen and the command line say **CPU and GPU only** for the second kind: what the Mac draws from the wall is
higher. On an Intel Mac the processor's figure includes its integrated graphics, and a separate card is added from its
driver.

Days recorded before 0.5.0 count only where the Mac reported the power of the whole machine.

## What it costs

In **Settings > Energy**, give the price of a kilowatt hour and choose the currency. With no price, only kWh is shown.
The cost is the energy recorded so far times that price: there is no forecast, tiers or taxes.

## Energy per app

Where the kernel counts the energy of each process, the Processes screen has a **Power** column, the app page shows
power now and energy today, and this screen lists the apps that used the most today. **Intel Macs do not count it**, so
none of this appears there, and nothing is estimated in its place. The Apple silicon reading is not yet confirmed on
hardware.

An app's energy is added up once a minute, and only for the heaviest apps (see
[History](history.md#what-each-app-used)). A program that started and ended within a minute is not counted, so the apps
do not add up to the Mac's total.

## The battery

- **Charge, health and cycles**, the capacity now and by design in mAh, the voltage of each cell where the battery
  reports it, and the charger.
- **A timeline** of the charge today, and the **health** of each day over the last year, from the history.
- **Time on battery** since the charger was last seen.
- **Drain with the screen on**, in percent an hour, from the minutes on battery with the screen lit for the whole
  minute, over the last 7 days. It needs 30 minutes of them.
- **Drain asleep**: macmetry notices that the Mac slept by the difference between a clock that stops in sleep and one
  that does not, and compares the charge before and after. Sleeps during which it was charged are left out. It needs an
  hour of sleep over the last 7 days, and macmetry running before and after.

The battery readings are tested with made-up data: the development Mac has no battery. Reports from laptops are
welcome.

## What keeps the Mac awake

The apps holding off sleep, or keeping the display on, right now: what each one holds, since when, and the reason it
gave macOS. A program asking on behalf of another is listed as the other one.

A reason can name a document or a site. It is shown on your Mac, in the app and in `macmetry awake`, **never stored**,
and **never sent to an assistant**.

## The same on the command line and for assistants

```bash
macmetry energy --days 7     # kWh per day, and the cost if there is a price
macmetry awake               # what keeps the Mac awake
macmetry battery             # capacity and cells too
```

The [MCP server](mcp.md) has `energy_usage` and `keeping_awake`.
