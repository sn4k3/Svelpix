# ADR 0019 — File Explorer menu as a small context-menu handler

Status: Accepted

## Context

Windows users want to compress or convert files from the right-click menu,
with every profile and format of the app, custom profiles included. Four ways
to add such a menu were built and tried on Windows 11 (26300):

| Way | Result |
| --- | --- |
| Registry verbs with `DelegateExecute` | At most 16 entries in total, and the menu disappears with more than 100 selected files |
| `IExplorerCommand` in a DLL (`ExplorerCommandHandler`) | At most 16 entries in total |
| `IExplorerCommand` in a program (`LocalServer32`) | Did not appear |
| `IContextMenu` handler in a DLL | All 332 test entries, 1,500 selected files, under 2 ms in the worst case |

The first level of the Windows 11 menu accepts only handlers from a package
with a signed identity. Releases are not signed.

## Decision

`svelpix-shell` is a classic `IContextMenu` handler, registered per user for
folders and for each supported extension. On Windows 11 it is under **Show
more options**.

- **The DLL knows nothing about images.** Explorer loads it into its own
  process, so it only reads `menu.json`, shows it and, on a click, writes the
  selection to a request file and starts `<desktop> --explorer <request>`.
  Every COM entry point catches panics. A missing or unreadable menu file
  shows no menu.
- **The app writes the menu** to `%LOCALAPPDATA%\svelpix\explorer` at each
  start and whenever settings or language change. Entries come from the same
  profile and format lists as the app's own controls. Each entry carries a
  command that only the desktop app interprets.
- **Inspect also runs in a second desktop process**, as one window that only
  reads the files. It does not wait for running jobs.
- **A profile runs in a second desktop process, not in the CLI.** The CLI
  has its own defaults, no saved destination and a console window. The
  desktop process uses the saved settings and the same batch code as the main
  window, with a small progress window. Runs wait for each other through a
  lock file; the replacement journal's lock keeps them apart from the app.
- **One menu per account, one app per settings folder.** "Open in" goes to the
  app of the settings the menu was made from. A copy with its own settings
  folder writes the menu only when you turn it on there and no other copy's is
  registered.
- **Nothing is guessed.** If a run needs a decision (output folder, deleted
  custom profile, unreadable settings), the app opens with the files and the
  reason, and nothing starts. "Open in Svelpix" never starts work either.
- **Explorer loads a private copy.** It keeps a DLL open until it exits, so
  the app registers a copy named after the file's contents. The installed
  file is never locked and updates and uninstalls are not blocked. Old copies
  are deleted at a later start.
- **The app registers, the installer only unregisters.** The MSI sets a
  default (`explorermenu`) that the app reads; the user's own choice in
  Settings wins and is not part of an imported settings file.

The Send to shortcut is removed: the menu does the same and more.

## Consequences

- `extension` and `registration` in `svelpix-shell` may use `unsafe`, with a
  safety comment on every block (see [0017](0017-system-codecs-unsafe-exception.md)).
- After an MSI upgrade the menu is missing until the app starts, which the
  built-in updater does.
- An uninstall leaves the menu data and DLL copy (under 1 MB) in the local
  data folder; `scripts/uninstall.ps1` removes what Explorer does not hold.
- Turning the menu off, or deleting a portable copy without turning it off,
  is described in the [user guide](../USER_GUIDE.md).
- Desktop tests compare the class id and registry keys in `Package.wxs` and
  `uninstall.ps1` with the code.
