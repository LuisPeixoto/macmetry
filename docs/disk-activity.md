# Who is using the disk

**Disk > Activity** answers what is reading and writing right now, at two levels.

## Without a password

The processes of your user that are reading or writing, busiest first, grouped under a name that says something: the
app that owns them, or the project a `node` or `python` script belongs to. Parts of macOS get plain names (`mds_stores`
is shown as *Spotlight, indexing*). The technical name and process id stay visible. Open a row to see files the process
has **open**; open does not mean being read at this instant.

macOS does not let an ordinary program see the processes of other users or of the system.

## See everything

**See everything** asks macOS to run `/usr/bin/fs_usage` as administrator. The password window belongs to macOS;
macmetry never sees the password and installs nothing. You then see each read and write: time, process, file, size, and
whether it reached the disk or was answered from memory (cache).

The trace stops when you press **Stop**, leave the tab, hide or close the window, quit, or after 10 minutes. The list is
kept in memory only and is never written to disk. Only one program can trace a Mac at a time, so it will not start while
Instruments or another `fs_usage` is running.

Under very heavy activity macOS drops trace events, so treat the list as what is happening, not as a complete record.
A file opened before the trace began can appear only when it reaches the disk itself.
