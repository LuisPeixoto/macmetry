# The menu bar

macmetry puts an item in the menu bar with up to six live readings, for example `CPU 23%  61°`.

## Choosing what it shows

**At a glance > Menu bar**: CPU, memory, temperature, power, network, GPU and, on a laptop, the battery. Put them in
the order you want with the arrows or by dragging a row. A reading your Mac cannot provide is left out, so a desktop
without a power reading simply shows less.

- **Small charts.** CPU, memory, GPU and network can carry the last eight readings as bars. They are drawn in one
  colour, which macOS paints to suit a light or a dark menu bar. A network chart is drawn against at least 100 KB/s, so
  background traffic does not look like a busy line. VoiceOver reads the numbers.
- **One item per reading.** Each gets its own place in the menu bar, beside the macmetry mark. Arrange them by holding
  ⌘ and dragging; macOS remembers where you put them until you change the order in the app.

Whether the item shows at all is in **Settings > Menu bar**.

## The popover

Click an item for a compact view: what is slowing the Mac, when the [diagnosis](diagnosis.md) finds something; bars for
CPU, memory, GPU and battery; drives that need attention; the three apps using the processor most, with their memory;
and a button to open the window. When an app stands out, a second button asks, in the window, whether to quit it.
Nothing quits without your click there. The popover closes when you click elsewhere.

A right click on the item opens a menu with the window, the [compact window](glance.md#compact-window) and Quit.

## Living in the menu bar

- **Keep running when the window closes** (on by default): macmetry keeps recording history and checking alerts.
  Turned off, closing the window quits macmetry, widgets and compact window included.
- **Hide the Dock icon**: macmetry lives only in the menu bar. It needs the menu bar item to be shown, and macmetry
  refuses the combination that would leave no way to open it.
- Clicking the Dock icon, when it is shown, brings the window back.

## Cost

macmetry reads the Mac every second (configurable from 0.5 to 5 seconds). With the window closed it reads only what the
menu bar, history, alerts, widgets and compact window need, and does not read processes.
