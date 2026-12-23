# Disk map and cleanup

**Disk** in the app shows what fills a disk and lets you remove what you no longer need. The same analysis is on the
command line (`macmetry disk`, see [Command line](cli.md)) and, if you allow it, on the
[MCP server](mcp.md#disk-tools).

## Analyze

Pick the startup disk, another volume or any folder, then **Analyze**. Names and sizes are read, never the contents of
files, and nothing leaves your Mac. The startup disk usually takes well under a minute; a large external disk can take
several. You can cancel at any time.

## Read the map

The rings and blocks take keyboard focus: arrows move between items, Enter opens one, `Shift+F10` opens its menu, and
Backspace goes up.

| Tab | What it shows |
|---|---|
| **Map** | Rings, blocks or a tree of the opened folder, three levels deep, beside a list of what is inside. Click to open a folder, the centre of the rings (or Backspace) to go up. Search finds folders, and files of 1 MB or more, by name. |
| **Files** | The largest files, the old ones (by the date of the last change) and duplicates. |
| **Cleanup** | Rust `target` folders, `node_modules` of idle projects, Xcode DerivedData, iOS simulators, old installers and app caches, each with how it comes back. Nothing is preselected. |
| **Volumes** | Free space, what grew since the previous analysis, and the speed of each physical disk. |

Colours follow the folder a thing belongs to; switch to **Kind** to colour by what it is. Very small items are drawn
together as a hatched block: click it to list them.

Every table sorts by clicking a heading, resizes by dragging the edge of a heading (double-click to reset), hides
columns, filters, selects several rows (Shift-click for a range) and copies as CSV. Drag the divider beside the map to
make the list wider.

Right-click an item (or press Shift+F10 on it) to show it in Finder, preview it with Quick Look, copy its path or add it
to the removal list.

## Why the numbers can differ from other tools

- Sizes are the **space a file takes on disk**, counted in 1000s as Finder does.
- A file with several hard links is counted once.
- **APFS copies share their space.** The files can add up to more than the volume has in use, and removing one copy may
  free nothing. Copies are marked where macOS reports them.
- What the analysis cannot see (parts of the system, snapshots, folders it may not read) appears as its own entry, so
  the total still matches the volume.
- Symbolic links are not followed and other volumes are not entered.

## Full Disk Access

macOS keeps some folders private. When folders could not be read, the map says how many and offers **Open System
Settings**: add macmetry under Privacy & Security > Full Disk Access and analyze again. Builds that are not signed may
have to be added again after an update.

## Removing

Add items to the list, then **Review and delete**. You see every item and its size, and what will not be removed and
why. The default is the **Trash**, from where Finder can restore; space is only freed when you empty it. **Delete
permanently** is a separate button with a second confirmation and cannot be undone.

These are never removed: the system folders, the root of any volume, your home folder and its standard folders, your
`~/Library` (except caches, logs, DerivedData and simulators), `.ssh`, `.gnupg`, macmetry's own data, and any folder
that holds one of them. An item that was replaced after you confirmed, or a file that changed, is left alone. A folder
goes with whatever is inside it at that moment. In duplicates, one copy of each group
always stays, and the copies are compared again before you confirm.

## What grew

After each analysis in the app, macmetry remembers the sizes and paths of the large folders in `scans.sqlite` (up to 20 analyses).
Turn it off or erase it in **Settings > Disk analysis**.
