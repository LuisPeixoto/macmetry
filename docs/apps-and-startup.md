# Apps and startup

**Apps and startup**, under *Go further*, lists what is installed and what opens with your Mac.

## Installed apps

The apps in `/Applications` and your own `Applications` folder, with their size, when Spotlight last saw them opened
and the processors they have code for. Sizes are measured one at a time, so they fill in after the list.

Choose an app to see what it left in your Library. macmetry looks for the app's exact identifier in Caches,
Preferences, Application Support, Containers, Logs, Saved Application State, HTTPStorages, WebKit and LaunchAgents.
A name that only looks like it is never matched.

- **May be shared** marks folders found by the app's name, group containers, and everything when a second copy of the
  app is installed. They are not chosen for you.
- **Needs an administrator** marks what is in the system's `/Library`. It is listed and never removed.
- macOS may ask whether macmetry can read other apps' data. If you refuse, what it cannot measure says so.

## Removing an app

**Move to the Trash** shows the list and does nothing until you confirm it. Everything goes to the Trash, never deleted
for good, so you can put it back. The list is checked again when you confirm.

- An app that is open has to quit first; macmetry offers the usual question to quit it.
- Apps made by Apple and macmetry itself are not offered.
- Some apps installed by a package or the App Store need an administrator to move. macmetry reports the failure and
  does not ask for your password.
- A launch agent moved to the Trash may stay loaded until you log out.

## Startup items

Login items, agents and daemons, with the memory each holds now. Only **your own agents**, in
`~/Library/LaunchAgents`, can be turned off and on, after a confirmation. macOS manages the rest in **System Settings >
General > Login Items**, which the button opens; what you turned off there shows as *Off in System Settings*.

macOS does not say how long each item adds to startup, so macmetry does not guess.

Login items come from macOS's record of background items, which is not documented. If a future macOS changes it, those
entries disappear from the list and the rest stays.

## Command line

```bash
macmetry apps installed                     # the list
macmetry apps installed --sizes             # with each app's size
macmetry apps installed --leftovers Zoom    # what one app left, read only
macmetry startup                            # what opens with the Mac
```

The command line removes nothing and turns nothing off.
