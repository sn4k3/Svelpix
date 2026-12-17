# Privacy

- **No network.** Svelpix makes no network requests: no telemetry, analytics,
  crash upload, update check, account or activation. The MCP server uses
  stdio only and opens no port.
- **Local processing.** Images are read, processed in memory and written to
  the output folder you choose. Nothing is sent anywhere.
- **What is stored.** Your settings (language, theme, profile and custom
  profiles, auto-optimize, recursion, copy destination and suffix, output
  folder, replacement and backup choices, unsigned copies, onboarding flag and
  history preferences) in `settings.toml`, and the local history in
  `history.sqlite3`. Both live in the data folder: `%APPDATA%\svelpix` on
  Windows, `~/.config/svelpix` on Linux, `~/Library/Application
  Support/svelpix` on macOS, or the folder named by `SVELPIX_CONFIG_DIR`.
- **History.** For each processed file: date, interface (app, CLI or MCP),
  profile, engine version, file paths, BLAKE3 fingerprints of the original
  and the output, status, reason code and detail text, method, quality,
  score, sizes and the validation report. Never pixels, thumbnails or
  metadata values. Dry runs are not recorded. *Privacy mode*
  (`privacy_mode = true` under `[history]`) keeps fingerprints and
  results but no paths and no detail text. Entries older than
  `retention_days` (default 365; `0` = forever) are deleted after each
  batch. `svelpix history clear` or **History → Clear history** in the app
  deletes everything; `enabled = false` stops
  recording and reading it. `svelpix optimize --no-history` skips it for one
  run.
- **In-place journal and backups** (only when you replace originals: the
  app's **Replace originals**, CLI `--replace` or an authorized MCP request).
  The journal
  (`journal.sqlite3` next to the settings) stores the path, the BLAKE3
  fingerprints of the original and the result, temporary and backup paths,
  state and time of each replacement. Backups are full copies of the
  replaced originals under `backups` (or in the folder or system trash you
  chose in the app). Both stay on your computer, are
  separate from the history (clearing history does not touch them) and are
  kept until you delete them.
- **Metadata.** Optimized copies keep the original metadata exactly, including
  GPS location if present. Svelpix does not remove metadata; strip it with
  another tool before sharing if you need to.
- **MCP.** An agent connected to the server can only read inside the folders
  you grant with `--allow-read` and write copies inside `--allow-write`.
  Responses contain paths inside those folders, sizes, reason codes and
  scores, never metadata values or pixels. Whatever the agent receives is then subject to
  that agent's own privacy terms.
- **Bug reports.** Issue forms never require uploading an image. Review JSON
  output before posting it: it contains file names and paths.

To remove all local data, delete the data folder. **Settings → About → Open
data folder** shows where it is.
