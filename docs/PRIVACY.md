# Privacy

JPEG, PNG, GIF, WebP, TIFF, AVIF, JPEG XL and supported HEIC files
are processed locally. HEIC uses the codecs installed on the system. See
[format capabilities](COMPATIBILITY.md#format-capabilities).

- **One network request: the update check.** The desktop app asks the
  GitHub releases API of the project repository whether a newer version
  exists, a few seconds after start and then every 12 hours. It sends a
  plain HTTPS request with a generic user agent (`svelpix-updater/<version>`)
  and nothing about you, your files or your settings; GitHub sees your IP
  address as with any web request. Turn it off in **Settings → Updates**
  (or `check_automatically = false` under `[updates]` in `settings.toml`);
  **Check for updates** and `svelpix update` then check only when you ask. A
  download happens only after you choose **Install and restart**, and only from the
  release's own assets. There is no telemetry, analytics, crash upload,
  account or activation. The CLI and the MCP server make no network
  requests except `svelpix update`; the MCP server uses stdio only and
  opens no port.
- **Local processing.** Images are read, processed in memory and written to
  the output folder you choose. Nothing is sent anywhere.
- **Watched folders.** Folder choices are kept in local settings. Watching
  runs only while the app is open. Results follow the same history and privacy
  settings as a manual run. Settings exports can contain folder paths.
  Importing settings clears watched folder choices and turns watching off.
- **What is stored.** Your settings (language, theme, profile and custom
  profiles, auto-optimize, recursion, copy destination and suffix, output
  folder, replacement and backup choices, unsigned copies, onboarding flag and
  history and update-check preferences, including a skipped version and the
  time of the last check) in `settings.toml`, and the local history in
  `history.sqlite3`. Both live in the data folder: `%APPDATA%\svelpix` on
  Windows, `~/.config/svelpix` on Linux, `~/Library/Application
  Support/svelpix` on macOS, or the folder named by `SVELPIX_CONFIG_DIR`.
- **History.** For each processed file: date, interface (app, CLI or MCP),
  profile (for optimized copies also its custom settings), engine version,
  file paths, BLAKE3 fingerprints of the original
  and the output, status, reason code and detail text, method, quality,
  score, sizes and the validation report. Never pixels, thumbnails or
  metadata values. Dry runs are not recorded. *Privacy mode*
  (`privacy_mode = true` under `[history]`) keeps fingerprints and
  results but no paths and no detail text. The row of a replaced original
  also keeps the number of its entry in the replacement journal, which does
  store the path (see below). The default `retention_days = 0`
  keeps entries forever. With a positive value, older entries are deleted
  after each batch. `svelpix history clear` or **History → Clear history** in the app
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
- **Metadata.** By default optimized copies keep the original metadata
  exactly, including GPS location if present. Turn on **Settings → Optimization
  settings → Remove metadata** to drop EXIF (including location), XMP, IPTC and
  comments from the output (see the
  [user guide](USER_GUIDE.md#settings)). **Remove location** drops only where
  the photo was taken and keeps the rest; it does not check captions, keywords
  or a camera maker's private notes. The strip setting applies to the copy and also removes GIF comments.
- **MCP.** The server reads from folders you grant with `--allow-read`, or
  from any path accessible to it if you enable `--allow-read-all`. Copies need
  `--allow-write`. Replacing an authorized original also requires
  `--allow-replace` and an explicit request. The app builds the configuration
  locally and keeps its folder and permission choices in memory. It applies
  when you copy it into your MCP client. Responses contain paths, sizes,
  reason codes, scores and the names of your saved profiles. The agent's own privacy terms apply to what it
  receives.
- **Map links.** In the Inspect window, choosing a map site opens it in your
  browser with the photo's coordinates in the link, so that site receives
  them. Nothing is sent until you choose one.
- **Bug reports.** **Help → Report an issue** opens the GitHub form with the
  version, platform and system report (displays, language, data folder with
  the home folder shown as `~`, component versions) filled in. They are part
  of the link, so GitHub receives them when the page opens; the issue is only
  created when you submit it. Issue forms never require uploading an image. Review JSON
  output before posting it: it contains file names and paths.

To remove all local data, delete the data folder. **Settings → About → Open
data folder** shows where it is.
