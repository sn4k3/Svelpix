# 0026: Progress and buttons on the Windows taskbar

Status: accepted, 2027-01-01

## Context

Long work should be visible, and controllable, without bringing the window
forward. Windows offers this on a window's taskbar button (`ITaskbarList3`):
a progress bar, and up to seven buttons under the preview. Button clicks and
"your taskbar button exists" arrive as window messages, which GPUI does not
pass on.

## Decision

- `svelpix_shell::taskbar` holds the Windows calls behind a safe API, using the
  `windows` crate the workspace already has.
- It reads the clicks through a window subclass (`SetWindowSubclass`) on the
  window's own thread. The subclass passes every message on except its own two
  button clicks, only hands a click on (it never re-enters the app), and is
  removed when the window is destroyed or its owner is dropped.
- When to show what is decided in the desktop app, from the numbers the window
  itself shows, and is tested without Windows calls.
- A failing call is ignored. The taskbar only mirrors the window.

## Consequences

- `taskbar` in `svelpix-shell` may use `unsafe`, with a safety comment on every
  block (see [0017](0017-system-codecs-unsafe-exception.md)).
- Windows cannot remove preview buttons once added, so they are hidden while
  nothing runs.
- Linux and macOS are unchanged.
