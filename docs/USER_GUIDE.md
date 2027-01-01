# User guide

Svelpix optimizes and converts JPEG, PNG, GIF, WebP, TIFF, AVIF, JPEG XL, SVG,
ICO, ICNS and, with the system codecs, supported HEIC images, and converts BMP,
TGA, QOI and Netpbm files. The desktop app saves same-format copies by
default; [Convert](#converting-image-formats) writes them in another format.
See [format capabilities](COMPATIBILITY.md#format-capabilities) for the formats
and variants it can process. For the command line, see [CLI.md](CLI.md).

On Windows, Svelpix runs on Windows 11 and Windows 10. Windows 10 was tested on
version 22H2 (x64): installing, updating from 1.2.0, the File Explorer menu and
drag and drop. HEIC and **Start at Windows sign-in** were not checked there.

## First run

1. Start `svelpix-desktop`.
2. Under **Output**, choose where copies go:
   - **Same folder** (default): each copy is saved next to its photo, for
     example `IMG_0001-svelpix.jpg`. Set your own suffix or name in
     [**Name or suffix**](#naming-copies) below. Files whose name already ends
     with the suffix are treated as earlier copies and are not optimized again.
   - **A folder of your choice**: select **Choose output folder**. Copies go
     there, mirroring the structure of what you dropped.

   Your originals stay where they are, unchanged. If a copy with the same
   name exists, a new copy is saved as `name (1).jpg`, unless the existing
   file is identical: then nothing is written and the photo shows as skipped.
3. That's it. Every choice in the side panel is saved and restored on the next
   start, including replacement and backup options.

## Optimizing

- **Drop** photos or folders onto the window, or use **Add files** /
  **Add folder**. The file picker offers **Images** and individual format
  filters. A disabled format can still be added and appears as skipped.
- **Paste** (Ctrl+V) adds the images and folders you copied in the file
  manager to the Optimize or the Convert list, whichever is open. Copied
  paths, one per line, work too.
- A file or folder that is still **Waiting** in a list is not added to it
  again. Once it is finished, you can add it again.
- With **Auto-optimize** on (default), processing starts immediately.
  Otherwise, press **Optimize**.
- Folders are scanned recursively unless you turn this off in Settings.
  Shortcuts, symbolic links and junctions are never followed.
- Each row of the queue shows the result: the new size and the saving, or the
  reason the file was left alone.
- **Pause** stops after the files in progress, **Resume** continues, and
  **Cancel** stops the batch; finished files stay finished. **Clear list** removes
  finished rows. **Open folder** opens the output folder, when copies go to a folder.
- Above the list, **Search files** filters by name, the filter buttons show
  *All*, *In progress*, *Optimized*, *Skipped* or *Failed* rows, and the order
  buttons sort by when files were added, name, size or savings.
- Click a row to select it, Ctrl+click (Cmd+click) to add or remove rows, and
  Shift+click to select a range; Ctrl+A selects every visible row. The
  arrow keys, Home, End, Page Up and Page Down move the selection and scroll
  the list; hold Shift to extend it. With rows selected you can **Retry**
  failed, cancelled or skipped files, **Remove from list** (files on disk are
  not touched; the Delete key asks first) or **Show in folder**.
- Closing the window while a batch or an update install is running asks
  first. **Close anyway** stops the work: finished files are kept,
  unfinished ones are not written, and the window closes once the work has
  stopped. With **Close to the tray** turned on, closing only hides the window
  and the work goes on (see [Tray icon](#tray-icon)).
- On Windows, work that takes more than a second also shows on the app's
  taskbar button: how far it is, moving while there is no share to show yet
  (one large file), yellow while paused. It turns red when longer work ended
  with failed files while you were elsewhere, until you return to the window.
  Point at the button to **Pause**, **Resume** or **Stop** from the preview.
  Stop asks first; for a watched folder it stops only the current batch.
- If the app closes before a batch finishes, the unfinished items are
  restored the next time it starts (turn this off in Settings ›
  Processing). Restored items do not start on their own; press **Optimize**.

### Right-click menu in Windows File Explorer

Select one or more images or folders in File Explorer, right-click the
selection and open the entry with the app's name. On Windows 10 it is in that
menu; on Windows 11 it is under **Show more options** (or hold Shift while
right-clicking).

- **Optimize › Open in Svelpix** and **Convert › Open in Svelpix** add the
  files to the Optimize or the Convert list. Nothing starts on its own, even with
  Auto-optimize on.
- **Optimize ›** a profile optimizes the files right away with the settings
  saved in the app: destination, metadata, resizing and so on.
- **Convert ›** a format **›** a profile converts them right away with the
  settings of the Convert page. PNG, TIFF, BMP, ICO and ICNS copies are always
  lossless, so they offer only that profile.

- **Inspect** opens a window with everything the files contain, without
  opening the app ([Inspecting an image](#inspecting-an-image)).

The menu lists the same profiles (also your custom ones), formats and
language as the app, and follows them when they change. If **Replace
originals** is on, Optimize is called **Optimize and replace**, and it does
replace them, with the backup you chose. Convert always writes copies.

A small window shows the progress. It closes by itself when every file
succeeded and stays open to list files that were skipped or failed. **Cancel**,
or closing it, stops the work. Several clicks run one after the other. If a
decision is missing, such as the output folder, the app opens with the files
and says so.

The installed version turns the menu on by default; the portable ZIP does not.
Change it in **Settings → Integrations → Explorer integration** with **Show in the
right-click menu**. Turn it off before you delete a portable folder. After an
update, the menu returns when the app starts.

## Watched folders

Open **Settings → Watched folders** and select **Add folder…**. Choose where
its copies go, or turn on **Replace originals**, and check its settings. Then
select **Add folder…** again. Each folder has its own:

- output folder, or **Replace originals** (off) with its backup choice,
- **Include subfolders** (on) and **Also process images already in the
  folder** (off),
- optimization profile, resize, largest file size and name,
- **Formats** checkboxes for the types of images it can optimize,
- switches for metadata, location, HDR and the other Optimize options.

A new folder starts with the current Optimize settings. Later changes in
Optimize do not affect it. Minimum savings, excluded names and the number of
photos at once are shared with Optimize.

A new folder has all formats selected. A folder you watched before version
1.3.0 keeps the formats it already processed: SVG, ICO, ICNS, TGA, QOI and
Netpbm are unticked until you tick them. Going back to 1.2.0 drops a folder's
choice, and updating again starts it from the 1.2.0 formats.
Use **Select all** or **Clear all** to change the available checkboxes at once.
Formats turned off in **Settings → Formats** are unavailable in every folder.
Their folder choices take effect again when you turn them back on in Settings.
Files are matched by their contents and excluded files stay out of history.
A folder with no available format selected does nothing.

Saving a format change applies to the next batch without rescanning the folder.
Turning a format back on applies when files arrive or change. To pick up
existing files, use **Also process images already in the folder** when watching
starts. For command-line watching, use the existing `--disable-format` option.

In the list, the switch turns one folder on or off. The open folder icon opens
the watched folder and the folder with an arrow opens its output folder. A
folder that replaces originals has no output folder to open. The pencil edits the settings and the trash can removes the folder from the list
after a confirmation. Removing a folder never deletes files.

The app waits for new files to settle. Each folder uses its own **Replace
originals** switch; the one in Optimize does not affect it. While the switch is
off, copies go to the output folder. The output folder can be inside a watched folder and is excluded from monitoring. It cannot be the same as a
watched folder or contain one. When one watched folder is inside another, its
images use its own settings only. Turn it off to leave them to the outer
folder.

With **Replace originals** on, each new image is replaced as soon as it has
settled, if its optimized version is smaller. No confirmation is shown. By
default a verified backup is saved first, in the backup folder configured in
Optimize. To use a different location for this watched folder, select
**Back up to a folder** and click **Choose folder…**. The app creates a
`svelpix-backups` subfolder there. You can send the backup to the trash
instead, or keep none. If SVG, ICO or ICNS is selected, the folder warns you that
these source files may be rewritten without a backup. Resize,
largest file size and name apply to copies only. Replaced images are not
optimized again, and neither are originals you restore from a backup. Copies in
the output folder the watched folder used before are left alone. See
[Backups and recovery](#backups-and-recovery).

Images already in a folder are left alone unless you choose to include them,
also when the folder is on a drive that you connect later. Images added to a
watched drive while it was disconnected are processed when it returns.

Folders take turns, and watched images wait while another batch or savings
preview is running, or while a format comparison is open. If you start your own
batch during a watched one, it runs next, before the remaining watched images.

While a folder is watched, a folder icon beside **Help** shows the state in its
tooltip and turns to the warning color when a folder needs attention. Select it
to see progress and recent results, pause watching or cancel the current batch.
Images already being optimized finish when you pause. Arrivals continue to
queue while paused. An unavailable folder is shown in Settings and
retried.

When local history is enabled, it records watched results and helps skip images
already processed in the same folder. With private history, which stores no
paths, an image already processed anywhere is skipped. The manual queue is
separate.

Watching runs with the window open, minimized or hidden in the
[tray](#tray-icon). No images are processed while the app is closed, and images still waiting when you close it are not
remembered. Importing settings clears the watched folders.

### Open with on Linux and macOS

The Linux packages and the macOS app list Svelpix under **Open with** for
every picture format it opens: JPEG, PNG and APNG, GIF, WebP, TIFF and DNG,
BMP, AVIF, JPEG XL, HEIC and HEIF, SVG and SVGZ, ICO, ICNS, TGA, QOI and
Netpbm. Opened files go to the queue. Svelpix is offered as one of the choices
and does not set itself as the default app. For a format that no other
installed app opens, your desktop may still pick it, being the only choice.

An AppImage has no menu entry of its own. Tools that integrate AppImages add
one with the same list.

## Tray icon

While the app runs it shows an icon in the notification area on Windows, in the
menu bar on macOS and in the system tray on Linux. On Windows and Linux, click
the icon to open the window, and right-click it for the menu. On macOS a click
opens the menu:

- **Open** shows the window, also when it is minimized or hidden.
- **Watch folders** pauses and resumes all [watched folders](#watched-folders).
  It is available while at least one folder is switched on.
- **Check for updates** and **Settings** open the window there.
- **Quit** ends the app. While a batch or an update install is running, the
  window opens and asks first.

Three options in Settings › Appearance control it (plus starting at sign-in,
**Start at Windows sign-in** on Windows and **Start at login** on Linux and
macOS):

- **Show tray icon** is on by default. Turning it off removes the icon at once.
  If starting at sign-in was set to **Hidden in the tray**, it switches to
  **Minimized**.
- **Close to the tray** is off by default. When it is on, closing the window
  hides it, and running batches and watched folders go on. Use **Quit** in the
  tray menu, or Ctrl+Q (Cmd+Q) in the window, to end the app.
- **Start at Windows sign-in** (Windows) or **Start at login** (Linux and
  macOS) offers **Off** (default), **Minimized** and **Hidden in the tray**. A
  sign-in launch follows only this choice. It needs no administrator rights.
  See [Start at login](#start-at-login-on-linux-and-macos).
- **When Svelpix starts** controls normal launches and offers **Show the
  window**, **Minimized** and **Maximized**. Opening files with the app always
  shows the window.

Closing to the tray and starting hidden in the tray need the icon. Without it,
closing the window quits and a sign-in launch starts minimized instead of
hidden. Some Linux desktops have no system tray;
GNOME needs an extension such as *AppIndicator and KStatusNotifierItem
Support*. If the tray goes away while the window is hidden, the window comes
back after a few seconds.

To bring a hidden window back without the icon, start the app again.

### Start at login on Linux and macOS

Switching it on writes one file in your own folders:

- Linux: `$XDG_CONFIG_HOME/autostart/pt.ptrtech.svelpix.desktop` (normally in
  `~/.config`). An AppImage is started through the image file itself; if you
  move or rename it, choose the setting again.
- macOS: `~/Library/LaunchAgents/pt.ptrtech.svelpix.plist`. macOS may announce
  it as a background item and list it under **Login Items** in System
  Settings. If you move the app, choose the setting again.

**Off** removes the file. Svelpix only replaces or removes a file it wrote: if
another one is already at that path, the app says so and leaves the setting off.
An entry you switched off with your desktop's own tools shows as **Off**.
Removing a Linux package leaves the file, which the desktop then ignores; the
[uninstall script](../README.md#to-uninstall) removes it.

## Keyboard

Tab and Shift+Tab move between buttons and rows; Enter or Space activates the
focused one (on a row, it selects it).

| Keys | Action |
| --- | --- |
| Ctrl+O | Add files |
| Ctrl+Shift+O | Add folder |
| Ctrl+V | Add the copied images and folders to the queue or the Convert list |
| Ctrl+Enter | Optimize, or save and use the profile being edited |
| Ctrl+I | Inspect the selected files, or choose files to inspect |
| Ctrl+Shift+F | Compare formats for the selected image in Optimize or Convert |
| Ctrl+, | Open or close Settings |
| Ctrl+Q | Quit |
| Ctrl+= / Ctrl+- | Make the interface larger or smaller |
| Ctrl+0 | Reset the interface size to 100% |
| Ctrl+A | Select every visible row in the queue or the Convert list |
| Up / Down, Page Up / Page Down, Home / End | In the queue or the Convert list: select the previous or next row, move a page, or go to the first or last row; with Shift, extend the selection |
| Delete | Ask, then remove the selected rows from the list (files on disk are not touched); Enter confirms |
| Ctrl+1 / 2 / 3 / 4 | Go to Optimize, Convert, Statistics or History |
| F1 | Open this user guide in the browser |
| Ctrl, Ctrl | On the queue, open or close **Quick settings** (the queue settings switches) |
| Esc | Close Quick settings, cancel profile editing, close the preview, clear the selection, or leave Settings |
| 1 | In the comparison: actual size (1:1) |
| 0 | In the comparison: fit |
| S | In the comparison: switch between side by side and the slider |

On macOS, use Cmd instead of Ctrl (Ctrl, Ctrl stays Ctrl). Press Ctrl twice
within about half a second, without another key in between. Button tooltips
show their shortcut.

Each optimized row shows how it was compressed: **Q93** is the encoder quality
of the kept copy (the tooltip adds its SSIMULACRA2 score), and **Lossless**
marks a pixel-exact result. Quality numbers use each encoder’s own scale. An HDR photo written as SDR (with **Compress
as SDR** on) shows **HDR → SDR** instead of **HDR**.

Right-click a row (or press Shift+F10) for **Inspect**, **Open with default
app**, **Show in folder** and **Remove from list**. They act on every selected row;
a right-click outside the selection selects just that row first. Rows with a
copy open and show the copy.

## Inspecting an image

**Inspect** shows what a file contains. Select rows and press Ctrl+I, use the
row's right-click menu or the button above the list, or choose **Inspect** in
the File Explorer menu. With nothing selected, Ctrl+I asks for files. You can
also drop files on the Inspect window.

The badge before the file name is the real format, read from the contents and
not from the extension. The window shows a preview of the image, and below it
only the sections the file has:

- **File and image**: size, dates, dimensions, colour model, bit depth,
  transparency, frames, resolution and rotation.
- **Compression and encoder**: method, estimated JPEG quality, chroma
  subsampling, bits per pixel, the size compared with uncompressed pixels, and
  the software named in the file.
- **HDR and motion**: gain map or HDR curve, and the video of a motion photo.
- **Optimization**: whether the file can be optimized, and the reason if not.
- **Metadata**: comments, EXIF, camera, location, XMP, IPTC and the ICC profile.
- **Tables**: JPEG quantization and Huffman tables.
- **File structure**: each segment, chunk or box with its position and size.

Double-click the preview to open the image with your default app, or right-click
it to open it or show it in its folder.

Click a row to copy its name and value, the copy icon beside a section title to
copy that section, or **Copy report** for the whole report as text.

When the file has a location, the map pin beside **Copy report** opens it in
Google Maps, Apple Maps, Bing Maps, OpenStreetMap, HERE WeGo or Yandex Maps, in
your browser. The coordinates are part of the link, so the site you choose
receives them.

Left and Right (or the arrows at the top) step through several files, and Esc
closes the window. EXIF and codec names stay in English. Inspect only reads the
file and sends nothing by itself, but the report can include the location and the camera's
serial number: check it before you share it.

## Comparing before and after

Click the eye button on an optimized file in the list to see the original and the optimized
copy side by side. Both are read back from disk, so you see exactly what was
written. Scroll over either panel to zoom around the pointer or use the
minus and plus buttons. Drag a zoomed image to pan both views together.
Choose **1:1** to inspect compression artifacts at full resolution. At 100%,
one image pixel occupies one physical screen pixel, including on scaled
displays. Choose **Fit** to reset both panels. The comparison shows SDR.
Photos
with a wide-gamut color profile (Display P3, Adobe RGB) are converted to
sRGB for display, so colors the screen profile cannot show are clipped. Click *Close preview*, or press Esc, to
return to the list.

While the photos load, the panels show a placeholder with a soft shimmer (still when Reduce motion is on). The slider
button beside the zoom controls switches to a single view: the original is
left of a divider and the copy right of it, at the same zoom and position.
Drag the divider to compare, or press Tab to focus it and use the Left and
Right arrows (Home brings it to the middle of what is visible). The divider
is pinned to the photo: zoom and pan move it with the image. The app
remembers the view you chose.

By default the window is maximized when a comparison opens (**Maximize the
window while comparing photos** under Settings > Appearance). Closing the
comparison restores the window, unless it was already maximized or you
restored it yourself. The queue's progress bar and Clear queue are hidden
while you compare.

## Profiles

| Profile | What it does |
| --- | --- |
| Lossless | Optimizes eligible JPEG, PNG, GIF, TIFF, ICO, ICNS, VP8L WebP and lossless JPEG XL without changing pixels, and SVG without changing any value. It skips AVIF, HEIC, WebP without VP8L, and lossy JPEG XL. |
| Maximum Quality | Keeps only results that are visually indistinguishable in normal viewing (SSIMULACRA2 ≥ 95). |
| Balanced | High fidelity with practical savings (≥ 90). Recommended. |
| High Compression | Noticeably smaller files that still look close to the original (≥ 85). |
| Maximum Compression | Smaller files with a more aggressive trade-off (≥ 80). |
| Web & Sharing | Much smaller files to send or publish (≥ 70). They look good at normal size, but fine grain and detail can be lost, and smooth gradients can show blocks up close. Not for archiving: keep the originals. |
| Custom | Encodes once with your chosen settings, or searches adaptively within your quality range. Skips the photo if it falls short of the quality or savings requirements. |

Optimize keeps animation timing, loop count and frame rectangles in APNG and
WebP. APNG keeps the exact samples of every frame and its default image. For
animated WebP, Lossless recompresses VP8L frames and keeps VP8 frames as
stored. Scored profiles also compress VP8 frames and check every displayed
canvas. Resize refuses APNG and animated WebP.

### Saving a custom profile

Select **New** beside **Optimization profile**. Name the profile, choose the
settings below and select **Save and use**. The app remembers your selection.
Use **Edit** beside a saved profile to change its settings, rename it or
delete it. An active batch keeps its original settings.

- **Adaptive compression** (off by default) searches, like the built-in
  profiles, for a lower encoder quality that still meets your minimum
  SSIMULACRA2 score. The quality slider becomes a two-handle **Quality range**: the search starts at the top handle, never goes above it, and
  never goes below the bottom handle, even when a lower quality would still
  meet the score. The bottom starts at 40 (the lowest the search tries), so
  existing profiles behave as before. Sampling, tables and progressive
  coding stay as you set them.
- **Quality** (1–100) applies to JPEG, lossy WebP and JPEG XL, AVIF and
  HEIC. Lower values often produce smaller files with more visible artifacts.
- **Quality per format** gives JPEG, WebP, AVIF, JPEG XL or HEIC a quality of
  its own, or a range of its own with adaptive compression. Each encoder has
  its own quality scale: at the same number, WebP usually scores lower than
  JPEG, and AVIF and JPEG XL higher. Formats left off use the quality above.
- **Minimum SSIMULACRA2** (50–100) sets the acceptance threshold for the
  whole image and, where applicable, the reconstructed HDR image. The
  regional quality check also runs. Increase encoder quality if too many files
  miss your threshold. A low threshold may allow visible quality loss.
- **Chroma subsampling** (JPEG only) defaults to **Source**. Choose 4:4:4 for full color
  resolution, 4:2:2 to halve horizontal color resolution, or 4:2:0 to halve
  it on both axes. Grayscale images stay grayscale.
- **Quantization tables** (JPEG only) determine how detail is weighted. Robidoux is the
  default. Annex K and MS-SSIM are also available.
- **Progressive encoding** (JPEG only) encodes the image in multiple scans. Leave it off
  for sequential encoding.

Without adaptive compression, a custom profile tests a single encode. In
both modes the output must pass the same-format validation and minimum savings
(default 1% at any size). The savings thresholds apply to every supported
format.

### Format settings

In **Settings → Formats**, PNG offers optimization levels 0, 2 and 6.
AVIF offers speeds 10, 8 and 6. JPEG XL offers effort 5, the automatic
default (9 lossless, 7 lossy), and 10. Higher PNG levels and JPEG XL
effort or lower AVIF speeds can take longer. These settings are disabled
when you switch their format off. CLI and MCP accept values throughout the
supported ranges.

### Previewing the savings

**Preview savings**, above the start button, tries the waiting files with the
current settings and shows how much space you would save. Nothing is written
or added to the history, and the files stay in the list, ready to start. The
sizes are measured rather than estimated, so a preview takes about as long as
the real run. When some files would get no copy, the most common reasons are
listed below the result. It disappears when the files or settings change.

Files only wait when **Auto-optimize** is off, or when you add them with
**Open in Svelpix** from the File Explorer menu. **Convert** always waits, so
the button works there too.

### Largest file size

**Largest file size** keeps every copy under a size, for example for a form or
an email that refuses larger files. Choose one of the sizes from 100 KB to
25 MB, or **Custom…** to enter your own in MB, with one decimal (0.1 to 1000). 1 MB is
1,000,000 bytes here. Optimize and Convert each have their own limit.

- Copies already under the limit keep their usual quality. Larger ones are
  encoded again at the best quality that fits, below the profile's minimum
  score if necessary. The dimensions never change; to make them smaller, use
  [Resize](#resizing-copies) as well.
- A photo that cannot fit without clear damage (a SSIMULACRA2 score under 50)
  is skipped with `SIZE_LIMIT_NOT_MET`. So is one with no quality to lower,
  such as a large PNG in Optimize or a lossless conversion.
- With the **Lossless** profile in Optimize, a photo over the limit still gets
  a lossy copy: the limit comes first.
- HDR and motion photos over the limit are skipped, because they cannot be
  encoded again this way.
- APNG and animated WebP copies over the limit are skipped with
  `SIZE_LIMIT_NOT_MET` after their normal optimization.
- The limit applies to copies, not to replaced originals.
- The titles of **Resize** and **Largest file size** are highlighted, with an
  icon, while a new size or a limit is in use. So is **Replace originals**
  while it is on.

### Naming copies

**Name or suffix**, under **Output**, decides what copies are called. The
example below the field shows the result.

- Text without `{name}` or `{phone_name}` is a suffix: `-web` gives `IMG_1234-web.jpg`.
- Text with `{name}` is the whole name: `{date}_{name}` gives
  `2026-12-24_IMG_1234.jpg`.
- Empty gives the usual name: the suffix `-svelpix` for optimized copies in
  the same folder, and the original name for conversions and for copies in
  another folder.

The arrow in the field opens a menu of ready-made names, each with an example.
Choosing one fills in the field, which you can still edit:

| Choice | Pattern |
| --- | --- |
| **Default** | Empty: the usual name |
| **Profile** | `-{profile}` |
| **Profile and quality** | `-{profile}-q{quality}` |
| **Profile and score** | `-{profile}-s{score}` |
| **Dimensions** | `-{size}` |
| **Date and name** | `{date}_{name}` |
| **Date, time and name** | `{date}_{time}_{name}` |
| **Phone style** | `{phone_name}` |
| **Folder and name** | `{folder}_{name}` |
| **Camera and name** | `{camera}_{name}` |

Suffixes and names can use any of these:

| Placeholder | Becomes |
| --- | --- |
| `{name}` | The original name, without its extension. |
| `{phone_name}` | A whole name like those of phones, such as `IMG_20261224_183005`. It does not keep the original name. |
| `{date}`, `{time}` | When the photo was taken, such as `2026-12-24` and `18-30-05`. Without a camera date, the date in the file name; without that, when the file was last changed. |
| `{year}`, `{month}`, `{day}` | The parts of that date, for your own order: `{year}{month}{day}` gives `20261224`. |
| `{hour}`, `{minute}`, `{second}` | The parts of that time: `{hour}{minute}{second}` gives `183005`. |
| `{width}`, `{height}` | The size of the copy in pixels, as displayed. |
| `{size}` | Both, as in `1920x1080`. |
| `{folder}` | The name of the folder the original is in. |
| `{profile}` | The profile used, such as `balanced` or `web-sharing`, or the name of your custom profile. Conversions to a lossless format give `lossless`. Exports from the command line or MCP give their preset, such as `web`. |
| `{quality}` | The quality used, or `lossless`. |
| `{score}` | The SSIMULACRA2 score as a whole number, or `lossless`. |
| `{format}` | The format's extension, such as `jpg`. |
| `{original_format}` | The original's extension, such as `heic`. |
| `{camera}`, `{lens}` | The camera's maker and model, and the lens. |
| `{iso}`, `{aperture}`, `{focal}` | Numbers only, such as `100`, `1.8` and `50`. Write the rest yourself: `f{aperture} {focal}mm`. |

A photo without camera, lens or exposure data gives `unknown` for that part.
These values come from the original, so they appear in the name even when
**Remove metadata** is on. Long names of folders, profiles, cameras and lenses
are cut to 64 characters, and characters that file names cannot have become `-`.

`{name}` leaves out what the pattern already writes, so nothing appears twice:

| Original | Pattern | Copy |
| --- | --- | --- |
| `IMG_20261224_183005.jpg` | `{date}_{name}` | `2026-12-24_IMG_183005.jpg` |
| `IMG_20261224_183005.jpg` | `{date}_{time}_{name}` | `2026-12-24_18-30-05_IMG.jpg` |
| `Holiday 001.jpg` in `Holiday` | `{folder}_{name}` | `Holiday_001.jpg` |

This works for dates written year first, with or without separators, and for
the folder, camera, lens and size. A date or time in the name that differs from
the photo's is kept; times up to 5 seconds apart count as the same.

With **Optimize Svelpix copies again** on, a copy of a copy is named after the
original, so its suffixes do not add up: `photo-balanced-q94.jpg` becomes
`photo-high-compression-q86.jpg`. This uses the local history. A copy you
renamed keeps your name, and so do conversions.

For example, `-{size}` gives `IMG_1234-2560x1707.jpg`. The extension is added
for you. A name cannot contain folders, and one that is taken gets a number.

With a plain suffix, earlier copies in the same folder are left out when the
folder is added again. With **Optimize Svelpix copies again** on, copies you
add yourself are considered, and so are copies in a folder whose original is
no longer next to them. A copy of a copy gets a number instead of a second
suffix, always after the highest one there: with `photo-svelpix.jpg` and
`photo-svelpix100.jpg` in the folder, the next is `photo-svelpix101.jpg`.
Numbers have at least three digits (`001`), so the copies sort in order; a
folder that already uses more digits keeps them.
Suffixes that end in a digit or a separator are repeated instead. Copies named with placeholders are not recognized by
name: the history or the optimization comment can still skip them
(`ALREADY_OPTIMIZED`), but another folder is the safer choice for them.

## Resizing copies

**Resize**, below the profiles, applies size and aspect-ratio rules to copies.
Each copy keeps its format; see [Resizing](COMPATIBILITY.md#resizing) for what
each format keeps. It is unavailable while **Replace originals** is on:
originals are never resized. Choose **No resizing** or one of the built-in
rules:

| Rules | Effect |
| --- | --- |
| Web | Longest side up to 2560 px. |
| Email | Longest side up to 1600 px. |
| Full HD | Fits within 1920 × 1080 (1080 × 1920 for portrait photos). |
| 4K UHD | Fits within 3840 × 2160. |
| 12 megapixels | At most 12 MP. |
| Square 1:1 | Centre crop to 1:1, up to 1080 px. |
| Portrait 4:5 | Centre crop to 4:5, up to 1080 × 1350, whatever the photo's orientation. |
| Wallpaper 16:9 | Centre crop to 16:9, up to 3840 × 2160, whatever the photo's orientation. |
| Print 3:2 | Centre crop to 3:2 (2:3 for portrait photos), full resolution. |

Select **New** beside **Resize** to save your own rules: a long edge, a
bounding box (width, height or both), a megapixel limit and an aspect ratio
(Original, 1:1, 4:5, 3:2, 4:3, 16:9 or a custom `W:H`). Empty fields mean no
limit. By default the ratio and box turn with the photo (4:5 becomes 5:4 for
a landscape photo); **Fixed orientation** applies them exactly as entered.
Use **Edit** to change, rename or delete a saved rule set.

Rules are applied in the photo's displayed orientation: crop first, then the
smallest of the limits. Photos are never enlarged. A resized copy is encoded
at the lowest quality that keeps the active profile's SSIMULACRA2 score
against the resized image (95 for Lossless). Photos the rules leave
untouched are optimized as usual. Photos that cannot be resized safely
(HDR gain map, motion photo, camera credentials, data after the image) are
also optimized at their original size; the queue marks them **Not resized**
and the tooltip gives the reason. Resized copies show their new size.

## Converting image formats

In the desktop app, open **Convert** next to **Optimize** and drop images or
folders into its own file list. Pick a target format, then a **Profile**. Copies keep their
original size by default. Choose a resize preset to change their dimensions
and use the metadata and optimization comment switches as needed.

**Same folder** is the default and changes only the extension, unless you set
a [**Name or suffix**](#naming-copies). **Another folder** keeps the source folder structure in a destination you
choose. Existing names get a numbered copy. **Copy files from “Optimize”** adds the
Optimize list's files and folders once to the Convert list.

**Profile** lists the same profiles as Optimize, with their minimum
SSIMULACRA2 scores, including every custom profile you create, rename or
delete there. Convert keeps its own choice; the **Use the “Optimize” profile** icon
selects the one chosen there. Each copy gets the smallest file that still reaches the
profile's score. A custom profile also sets the quality (one value, or the
range adaptive compression searches, within what the format allows; a format
with its own quality uses that one), and its
chroma subsampling, quantization tables and progressive coding apply to JPEG
copies. With a built-in profile, JPEG copies use full or halved (4:2:0) colour
resolution, whichever gives the smaller file that meets the score. Under the list, Convert shows what the selected profile does for
the target: the quality range it searches, a custom profile's quality or
range (and its JPEG options for JPEG copies), or identical pixels for
Lossless. **Lossless**, at the top of both lists, keeps every pixel for
formats that can be lossless; choosing JPEG, AVIF or HEIC switches it to
Maximum Quality. Lossless-only targets (PNG, TIFF, BMP, ICO, ICNS) have no profile
to choose. Click **Convert** to start.
The list explains any skips. **Retry skipped**, beside **Clear list**, moves
skipped files back to pending so the next Convert batch uses your current
settings. The app runs one batch at a time.

The [CLI export command](CLI.md#svelpix-export-paths--o-dir-options) and
[MCP export tool](MCP.md#export_images) also make JPEG, PNG, WebP, AVIF,
JPEG XL, HEIC, GIF, TIFF, BMP, ICO or ICNS copies. For example, `svelpix export Trip -o Trip-png --format png`
creates PNG copies at the original dimensions. Add resize rules to crop or
shrink the copies in the same operation. The original files stay unchanged.

**Auto (smallest)**, the first target format, tries compatible formats and
saves only the smallest copy. It takes longer than a single format. Choose
TIFF, BMP, ICO or ICNS directly. Auto skips the source format unless it
replaces transparency with a background. For lossless still image conversion, Auto
tries PNG, WebP and JPEG XL. For a lossy source (JPEG, HEIC, AVIF, lossy
WebP or lossy JPEG XL), Auto tries PNG and GIF only when no other format gave
a copy: a lossless or palette copy of a lossy photo is always the larger one.
The copy gets the chosen format's extension.

PNG, TIFF and BMP always use lossless coding. TIFF writes `.tif` copies with 8- or 16-bit
grayscale or RGB, optional alpha, and supported ICC, EXIF, GPS and XMP. A copy
larger than 4 GiB is written as BigTIFF automatically.

Convert supports GIF, animated WebP and APNG at the original size. Auto
tries the other two formats and keeps the smallest passing copy. For a
lossy WebP, Auto tries APNG only if GIF produced no copy. Select PNG to
write a pixel-exact APNG with a `.png` extension from GIF or WebP.

WebP keeps exact alpha. With a scored profile, the smallest copy wins if
every canvas meets the SSIMULACRA2 target. GIF uses up to 256 colours per
frame. It keeps XMP, requires **Remove metadata** for EXIF, and skips
non-sRGB profiles. Use **Replace transparency with a colour** for partial
transparency in GIF. APNG and WebP can carry ICC, EXIF and XMP.

APNG delays are rounded cumulatively to milliseconds for WebP and to
10 ms steps for GIF. The result reports the rounding. APNG files with a
hidden default image are skipped. The Lossless profile needs every
16-bit APNG sample on its displayed canvases to map exactly to 8 bits.
Lossy WebP search is limited to 150 million canvas pixels across all
frames. Animations above a billion canvas pixels are skipped with
`RESOURCE_LIMIT`.

**SVG** files are drawn at their own size. When they become an icon, they are
drawn at 256 pixels on the long edge for ICO and 1024 for ICNS. A resize preset sets the size to draw at instead, and
may make the copy larger than the document, so choose it to get sharp large
pictures. Files with scripts, animation,
external pictures or fonts that are not installed are skipped. Text is drawn
with the fonts of this computer. See [SVG](COMPATIBILITY.md#svg).

**ICO** copies hold the sizes 256, 128, 64, 48, 32, 24 and 16 that the picture
is large enough for. A picture that is not square is centred on a transparent
square. Turn on **Remove metadata** for sources with EXIF or XMP. Icons cannot
be converted to another format.

**ICNS** copies are icons for macOS apps and folders. They hold the sizes 16,
32, 64, 128, 256, 512 and 1024 that the picture is large enough for, with the
entries for Retina screens, and follow the same rules as ICO. Use a picture of
at least 1024 pixels, or an SVG, to get every size. Icons cannot be converted to
another format.

`.icns` files that already exist are optimized without changing a pixel: their
PNG pictures are compressed again, and JPEG 2000 and older pictures are copied
as they are, so an icon made only of those is left alone. Replacing the icon
inside a signed `.app` bundle breaks the app's signature: optimize the icon in
the project that builds the app, before it is signed.

**AVIF** copies keep transparency exactly when it is made of 8-bit values, up to
35.6 megapixels. A transparent copy can be larger than the PNG it came from.

**TGA, QOI and Netpbm** files can be opened in Convert. The optimization queue
skips them, and their comments and author text are not copied. **Multi-page
TIFF** files can be optimized but not converted or resized, so no page is lost.

BMP files can be opened in Convert, including when Auto chooses the output format. The optimization queue skips BMP files. BMP output uses uncompressed RGB, expands grayscale to RGB, rounds 16-bit samples
to 8 bits per channel and embeds non-sRGB ICC profiles. If the source has
EXIF or XMP, turn on **Remove metadata** to convert it to BMP. TIFF and BMP
copies omit the export comment. WebP and JPEG XL offer both lossless and quality-scored
output. JPEG, AVIF and HEIC use the selected SSIMULACRA2 threshold. HEIC
requires a working system codec and writes 8-bit RGB. PNG, WebP, AVIF, JPEG XL, TIFF,
BMP, ICO and ICNS can preserve transparency. To get an opaque copy in any format, enable
**Replace transparency with a colour** and pick a background. The default
colour is white. Blending uses linear-light sRGB. With the switch off,
inputs with unsupported transparency are skipped. A file already in the
target format can be converted when it is a still image with an alpha
channel and the switch is on.

GIF keeps up to 256 colours. An image with that few converts exactly;
others must reach the quality target with a single palette, which photos
rarely do. GIF transparency is fully on or off, so partly transparent images
are skipped. GIF keeps XMP but cannot carry EXIF: photos with EXIF are
skipped unless **Remove metadata** is on. An opaque image with a wide-gamut colour
profile is converted to sRGB.

Enable **Convert HDR to SDR** to use the SDR base of a supported Ultra HDR
JPEG or Apple HEIF gain-map image. The output drops the gain map and the
list shows **HDR → SDR**. The switch is off by default. HDR without a safe
SDR path, including PQ and HLG sources, is skipped. Convert skips Motion
Photos. A photo whose gain map another tool
already removed, leaving only its metadata, is converted as SDR when the
switch is on.

Photos with private camera data that cannot be verified, often left behind
when another optimizer changed a camera file, are skipped with
`UNKNOWN_AUXILIARY_DATA`. So are GIF, WebP and JPEG XL files with private
data blocks from other tools. Enable **Drop unrecognised metadata** to remove that data and convert
them; every other check still applies, and data after the image is still
skipped. A GIF's loop setting is never removed. The switch is off by
default.

Conversion carries ICC, EXIF and XMP in compatible layouts. It applies EXIF
orientation to the pixels and normalizes the orientation tag. Metadata
removal keeps the ICC profile and omits EXIF and XMP from the copy.
**Remove location** omits only where the photo was taken.
[Largest file size](#largest-file-size), [Name or suffix](#naming-copies) and
[Preview savings](#previewing-the-savings) work as in Optimize.
When compositing requires rendering a source profile into sRGB, the copy
uses sRGB in place of that profile.

## Comparing conversion formats

Right-click an image in **Optimize** or **Convert** and choose **Compare
formats**. You can also select one row and press **Ctrl+Shift+F**
(**Cmd+Shift+F** on macOS).

A thumbnail of the original stays above the results, upright and on a neutral
grey that shows through transparent areas. It grows with the window. An image
that cannot be shown says so, and the comparison still runs.

The comparison uses the current Convert profile, resize, metadata, background
and size settings. It shows the original once and converts the other formats at
the same time, as many as the Processing settings and available memory allow. Pick another profile in the list above the results to compare with it.
Only formats without a result for that profile are converted, and all results
are kept until you close the comparison, so switching back is immediate. This
does not change the Convert profile. Lossless uses Maximum Quality for formats that need a scored profile.
The results are a table with the original in its first row and one row for each
other format. A gold star beside the format name marks the original.
Each accepted copy shows its **Target size**, its **Savings** (the
percentage smaller or larger than the original, and the difference in bytes)
and its SSIMULACRA2 score or an exact-pixel result. Scores and exactness are
measured against the prepared image when you resize or replace transparency.
Skipped formats show the reason in their row. A copy that Convert would keep
although it misses the target score is labelled under its score.

Click a column header to sort by it, and click it again to reverse the order.
The table starts sorted by target size, smallest first. When you pick another
column, names sort A–Z and sizes, savings and scores sort largest first, with
exact pixels counted as the highest score. Rows without a value
(queued, converting or skipped) stay at the bottom in both directions. The
original stays at the top.

Each accepted row is tinted by the size of its copy against the original:

| Tint | Meaning |
|---|---|
| Red | Much larger: 25% or more above the original |
| Gold | Larger, by less than 25% |
| Green | Smaller |
| Blue, with a trophy beside the format name and a **Smallest copy** label | The smallest copy of all, when it is smaller than the original. It appears once every format has finished, and equal sizes all get it |

A copy of the same size, a skipped format and an unfinished one have no tint.

Choose **Preview** to open the linked before/after viewer. Copies with different
dimensions appear side by side. To use a format, choose **Convert** in its row
or **Convert to this format** in the preview. This sets the target format and
the profile you are comparing with, and adds the image to the Convert list.
Click **Convert** there to write a copy.

The comparison writes no copies and makes no history entries. Closing it cancels
unfinished trials and lets waiting batch work resume.

## Content Credentials

A C2PA Content Credential signs a file as it is. The app skips signed files by
default: supported vivo X200 Ultra photos, and PNG, TIFF, SVG, JPEG XL and HEIC
files with a credential, including a PNG inside an ICO or ICNS icon. Even a
pixel-exact rewrite changes the bytes covered by the signature. Keep the
original for provenance.

To make unsigned copies, open **Settings** and enable **Omit C2PA Content
Credentials from optimized copies**. This preference stays on across batches
and restarts until you switch it off. A running batch keeps its original setting.
In the CLI, use `--unsigned-copies` with `optimize`. The copy has no
credential. A file left as it is, for instance because it would save too
little, keeps it. Credentials in other places, such as another camera's JPEG,
WebP, AVIF or GIF, count as unknown data and still block optimization.

When **Replace originals** is on, Settings shows a separate switch instead:
**Omit C2PA Content Credentials when replacing originals**. It is off by
default and is not inherited from the copies switch. With it on, the
replaced original no longer carries the signature; the signed file
survives only in the backup (Settings > Backups), so keep backups on if you
may need it. In the CLI, use `--replace --yes --unsigned-in-place`.

## Why was a file skipped?

Skips are a safety feature, not errors. Common reasons:

- **Savings would be too small**: the photo is already efficiently compressed.
- **HDR photo with a gain map**: Ultra HDR photos (for example from recent
  Android phones) are optimized: only the normal image is recompressed, the
  gain map is kept byte-for-byte, and the HDR result must pass the same
  quality check. Files from Google's reference encoder (libultrahdr) were
  tested. The app supports gray and RGB gain maps with shared parameters,
  plus RGB maps with per-channel ISO parameters. If an Ultra HDR JPEG records
  a main image size that is too small, the app can still make an HDR or SDR
  copy when the index and photo metadata both locate a complete gain map
  immediately after the main image, with nothing left over. A zero padding
  value on the gain map is accepted. Missing HDR data, conflicting locations
  or unsupported HDR layouts can still cause a skip. The tested vivo X200 Ultra
  layout keeps its RGB gain map, camera settings, QTI records and camera
  album trailer. The app corrects the MPF image size and offset on the copy.
  Photos from that camera without a gain map (such as 200 MP shots) keep the
  camera settings and album too, and **Remove camera debug data** applies to
  their QTI records. Resize and Convert skip them because they cannot keep
  the album. If another app already removed the album, Resize works, and
  Convert needs **Drop unrecognised metadata**.
  An HDR scene label alone does not establish
  that a JPEG contains a gain map.
- **Motion photo**: motion photos in the standard Motion Photo 1.0 layout,
  Ultra HDR motion photos (gain map followed by the video) and strict older
  Micro Video v1 files are optimized; the gain map and the video are kept
  byte-for-byte and checked again in the written file. Other layouts (vendor
  formats such as Samsung's trailer, unusual directories) are left alone so
  you never lose the video.
- **FlashPix extensions (FPXR)** in a recognized leading APP2 group are
  copied byte for byte, including embedded previews. Their size contributes
  to the output file size. For camera previews with a stale first Screen Nail
  offset, the app checks the layout and lengths before copying the original
  bytes unchanged. Unknown layouts are still skipped.
- **Qualcomm camera debug data** (`QTI Debug Metadata`), which many
  Qualcomm-based phones write into every photo and which can be several
  hundred KB, is only useful to the camera maker. When the record is
  complete, **Remove camera debug data** (on by default) removes it and
  keeps EXIF, location and everything else byte for byte. This is often the
  largest saving on these photos. Turn it off to keep the data unchanged
  (`--keep-debug-data` in the CLI); **Remove metadata** always removes it.
- **Extra data / metadata layout**: the file has structures Svelpix cannot copy
  exactly yet, so it does not touch it.
- **Color profile cannot be used**: the photo carries a color profile Svelpix
  cannot read for measuring quality (for example a printer or CMYK profile),
  so the lossy profiles skip it with `UNSUPPORTED_COLOR_PROFILE`. The
  Lossless profile still works. Wide-gamut photos (Display P3, Adobe RGB) are
  measured in their own colors.
- **Too large for the memory budget**: very large photos (roughly above
  200 megapixels with the lossy profiles) need more working memory than
  Svelpix allows itself by default, so they are skipped with
  `RESOURCE_LIMIT`. Raise the budget with `--memory-budget-mib` in the CLI.
  The Lossless profile needs far less memory.
- **Size limit** (`SIZE_LIMIT_NOT_MET`): no copy of acceptable quality fits
  the [largest file size](#largest-file-size) you chose.
- **Already optimized** (`ALREADY_OPTIMIZED`): Svelpix recognizes an earlier
  copy by its content in local history or by the optimization comment in
  JPEG, PNG and GIF. By default, a history match skips the copy. Without a
  history match, the comment allows a stronger profile to process it again.
  Custom profile comments are compared by their exact settings.
  Turn on **Optimize Svelpix copies again** to allow stronger compression,
  HDR or metadata removal, or a resize that changes the picture. A custom
  profile counts as stronger than another when its minimum score and lowest
  quality are no higher and at least one is lower; with a fixed quality, that
  quality must be lower. JPEG cleanup
  alone keeps the decoded pixels intact.

  Stronger compression and resizing of a JPEG, WebP, AVIF, HEIC or JPEG XL
  copy start from its original, so quality is lost only once. Svelpix looks
  for the original by name next to the copy (`photo.jpg` for
  `photo-svelpix.jpg`), then where the history recorded it. The history
  compares fingerprints, so an original that changed since is not used.
  Without a history entry, the file must have the same format, size and
  metadata, and look the same within the limits of the profile that made the
  copy. What the copy had removed, such as its location, stays removed. The
  new file must still be smaller than the copy. If no original qualifies,
  the copy itself is compressed again and loses a little more quality.
  Backups of replaced originals are not searched.
- **Format disabled** (`FORMAT_DISABLED`). The switches in **Settings → Formats**
  start on, including JPEG. Turn a format off to skip those source files before
  checking whether they can be processed.
- **System codec unavailable** (`CODEC_UNAVAILABLE`). HEIC uses the codecs
  installed on the system. On Windows, it needs Microsoft’s HEIF Image
  Extensions and HEVC Video Extensions, available in the Microsoft Store. On
  macOS, the built-in codecs are used. On Linux, it needs libheif with its HEVC
  plugins, for example the `libheif1`, `libheif-plugin-libde265` and
  `libheif-plugin-x265` packages on Debian and Ubuntu.
- **System codec not responding** (`CODEC_NOT_RESPONDING`). Windows only. When
  memory runs out, Microsoft’s HEIC codecs can stop answering. The app gives
  up on that file after a few minutes (more for large pictures) and goes on
  with the others. Close other programs and try again.
  After four such files in one run, HEIC is not tried again until you restart
  the app.
- **Content credentials** (`CONTENT_CREDENTIALS`). Signed files are skipped
  unless you allow [unsigned copies](#content-credentials).
- **Optimized by another app** (`OPTIMIZED_BY_OTHER_TOOL`): another
  optimizer, such as JPEGmini or jpeg-recompress, already compressed the
  photo and left its note in the file. Compressing it again saves little
  and can cost quality. Turn off **Skip photos optimized by other apps** in
  Settings (`--include-externally-optimized` in the CLI) to process such
  photos anyway; the other rules then still apply.

JPEG XL files are processed one at a time. Each briefly uses every processor,
even in Quiet mode. Other formats can continue processing during a JPEG XL job.

HEIC uses the quality profile for supported stills and tile grids.
Depth and other unsupported auxiliary images are skipped. **Compress as SDR
(discard HDR)** allows HEIC files with supported Apple HDR gain maps to be
optimized as SDR copies, with the gain map and its linked metadata removed.

The full list is in [COMPATIBILITY.md](COMPATIBILITY.md).

## History

Svelpix keeps a local history of processed files so it can recognize its own
outputs and report totals. It never leaves your computer and never contains
image contents. In the app, the **History** section of **Settings** turns it
on or off, switches *privacy mode* (no file paths are stored) and sets how long
entries are kept. The default is forever. You can also choose 30, 90 or 365
days. The **History** tab shows
the totals and the newest entries (local time, result, file name, and the
size change or the reason a file was skipped). Search for part of a source
or output file name or path, ignoring case. Entries without stored paths
appear when the search is empty. The buttons beside the search show only
optimized, converted, resized, skipped or failed files (cancelled ones
included). Right-click an entry to inspect or open the file, show it in its
folder or copy its path; the menu uses the written copy, or the original when
the copy is gone. The page shows 100 entries at a time and
the total number of matches. Select **Load more** to see the next 100.
**Clear history** deletes all entries (click twice to confirm).

An entry whose original was replaced has a **Restore original** button (also in
its right-click menu). It asks first, naming the file, then replaces the
optimized version with the original from the backup. The button is disabled, and
says why, when the original was already restored, there is no backup (none was
kept, it was removed, or it was moved to the Recycle Bin or Trash), the file is
gone or its size changed, or it was replaced again later (restore that newer
entry first). A file edited since the replacement is not overwritten: restoring
it is refused. Do not save the picture from another program while it is being
restored; a save that lands in the last instant of the restore is replaced.
Entries recorded by earlier versions offer the button only when the file path
and contents match exactly one replacement, and never in privacy mode. A private
entry stores no path: the question shows the one the replacement journal holds.
The **Statistics** tab compares
this session with the whole history (results and space saved) and, below,
breaks the history down: lossless versus re-encoded photos with their average
JPEG encoder quality, the average SSIMULACRA2 score across scored formats, the average and largest saving per image,
the space saved in each of the last 12 months (UTC) and the most common
reasons files were not optimized. The format chart shows the total number of
optimized files in its centre. The **Conversions** card counts exports that
changed format and shows the combined input and output sizes, the signed size
change and the most frequent source-to-target pairs. Same-format resized exports
are excluded. The current session panel also shows totals from the **Convert**
tab, including runs made while history was disabled. The same
options are under `[history]` in `settings.toml` (`enabled`,
`privacy_mode`, `retention_days`, default 0 for forever). From the command line,
`svelpix history list` shows recent entries in local time. JSON output and
stored timestamps remain in UTC. `svelpix history stats` shows totals and
`svelpix history clear` deletes the history. See [PRIVACY.md](PRIVACY.md).

## Settings

The title bar holds the **Optimize**, **Convert**, **Statistics** and **History** tabs. On its
right, the gear button opens **Settings** (or press Ctrl+, / Cmd+,); press it
again or Esc to go back. Choose a group in the sidebar. On Windows, the pin
button next to the gear keeps the window above other windows.

The **?** button beside the gear opens the Help menu:

- **About** opens the About group in Settings.
- **Website (GitHub)** and **Donate** (GitHub Sponsors, Ko-fi, PayPal).
- **User guide** (also F1), **What's new** (the changelog) and **Check for
  updates** (see [Updates](#updates)).
- **Report an issue**, **Ask a question**, **Suggest an improvement or new
  feature**, **Report an HDR or Motion Photo file** and **Report a security
  vulnerability** open the matching GitHub form in your browser. **Report an
  issue** fills in the version, the platform and the **Copy system
  information** report (your home folder is shown as `~`); the HDR form gets
  the version and platform. These values travel in the link, so GitHub receives them when
  the page opens. Review them, describe the problem and submit; nothing is
  posted for you. **Copy system information** puts the same report on the
  clipboard.
- **Open settings folder** opens the folder holding settings, history and
  backups.

The links come from `branding.toml`; an entry without a configured link is
shown disabled.

- **Appearance**: **Language** shows the resolved system language and all
  twelve available languages. **Theme**: *System* follows the system light/dark
  mode while the app runs; *Light* and *Dark* override it. Changes apply
  immediately. **Scrollbars** applies across the app and defaults to *System*.
  Windows follows **Always show scrollbars** in Accessibility. macOS follows
  the effective **Show scroll bars** preference. On Linux, scrollbars reveal on
  hover or while scrolling. Choose *Always show* to keep scrollbars visible
  wherever content overflows, or *While scrolling* to hide them after scrolling.
  **Save and restore window size** remembers the main window's
  last size and whether it was maximized. **Start at Windows sign-in**
  (**Start at login** on Linux and macOS) defaults to **Off** and can also
  start the app **Minimized** on the taskbar or **Hidden in the tray**. On
  Windows, uninstalling removes this startup entry and updating keeps it.
  **Show tray icon**, **Close to the tray** and **When Svelpix starts** (which
  offers **Show the window**, **Minimized** and **Maximized** for normal
  launches) are described under [Tray icon](#tray-icon).
  **Show profiles in a dropdown** changes the profile selector in
  Optimize, as does the button beside **Optimization profile**. **Save and restore window
  size** and this option are off by default.
- **Optimization settings**: the output folder, **Include subfolders when adding folders**,
  [unsigned copies](#content-credentials) and three opt-in output
  options, all off by default and applied to copies and replaced originals
  alike:
  - **Compress as SDR (discard HDR)** removes supported gain maps from Ultra
    HDR JPEG and Apple HEIC copies. For JPEG, the gain map, its MPF index,
    the HDR XMP packet and anything stored after
    the gain map (such as the vivo portrait blur album) are dropped. Such
    photos can then also be resized. HDR Motion Photos are skipped.
  - **Remove location** removes only where photos were taken: the GPS data,
    the coordinates and the city, state, country and location fields of XMP
    and IPTC, and the location of a Motion Photo's video. The camera, date,
    copyright and everything else stay. A photo whose location cannot be
    removed safely is skipped and left as it is. Captions, keywords and the
    camera maker's private notes are not checked, and neither is what the
    photo shows. **Remove metadata** already removes the location.
  - **Remove metadata** removes private metadata such as EXIF location,
    camera and date details, XMP, IPTC and comments where supported. The colour
    profile and display orientation are kept. JPEG, PNG, WebP, AVIF, JPEG XL and HEIC store
    non-default orientation in a one-tag EXIF. TIFF keeps its Orientation tag
    and removes EXIF and GPS directories and XMP, IPTC and Photoshop tags.
    JPEG also removes FlashPix data and keeps what an HDR gain map or Motion
    Photo needs to stay valid. Files with a C2PA Content Credential are skipped
    unless the unsigned option is enabled.
  The output is always checked like any other: the prepared file must pass
  the same inspection before it is encoded.
- **Add optimization comment** (on by default) adds a short comment to JPEG,
  PNG and GIF copies: "Optimized by Svelpix", its version and the profile. It
  helps identify and skip photos that are already optimized, including in
  other tools, and costs about 60 bytes. It is added even when metadata is
  removed. Svelpix also reads it to skip its own copies, even with history
  off or on another computer (see **Already optimized** under
  [Why was a file skipped?](#why-was-a-file-skipped)). Turn it off
  (`--no-comment` in the CLI) to leave the copies without it.
- **History**: see [History](#history).
- **Accessibility**: **Interface size** (75% to 200%, on top of the display
  scale; also Ctrl+= / Ctrl+- / Ctrl+0), **High contrast** and **Reduce
  motion**. *System* follows the operating system where it reports the
  setting (high contrast: Windows; reduced motion: Windows, macOS and Linux
  desktops with the XDG portal); *On* and *Off* override it.
- **Processing**: **Computer use** (*Quiet* keeps the computer responsive,
  *Balanced*, or *Maximum* uses every processor), **Most photos at once**
  (Auto or a limit, with choices based on the computer), the minimum saving a copy must reach (percent and size), **Skip files
  matching** (patterns such as `*.tmp, Raw/**`; `*` matches within a name,
  `**` across folders, `?` one character) and **Restore unfinished items
  after a restart**.
- **Integrations**: on Windows, turn the Explorer menu on or off, or add or
  remove the installed command line program's folder in your user PATH.
  Open a new terminal to use the updated PATH. Under **MCP**, choose read
  and write folders and copy the generated configuration into your client.
  Copy it again after changing the folders or permissions. See [MCP.md](MCP.md).
- **Maintenance**: **Export settings…** saves the current settings to a TOML
  file. The red **Import settings…**, **Reset appearance**, and **Reset all
  settings** actions ask for confirmation. Import replaces preferences and
  profiles, clears watched folder configurations and saved window size, and
  never enables replacing originals. Reset appearance restores language, theme,
  window, tray, profile display and accessibility options, and turns starting
  at sign-in off. Reset all settings
  also clears saved profiles and watched folder configurations. Photos,
  history records, and backup files are kept.
- **Updates**: **Check for updates automatically** (on by default; see
  [Updates](#updates)), **Include prerelease versions**, the result of the
  last check and **Check for updates**.
- **About**: the version, copyright and author, a link to the license, system details (operating system, build
  target, processor, memory in use and installed, graphics card and driver,
  displays, language, data folder) and the component versions
  (interface, decoder, encoder, transcoder, quality metric, result schema).
  **Copy information** puts all of it on the clipboard for a bug report;
  **Open data folder** shows where settings, history and backups are kept.

Select the red **Restore section defaults** button at the bottom of Appearance,
Accessibility, Optimization settings, Formats, Processing, History, or
Updates. The prompt names the section. Choose **Restore defaults** to apply
and save its defaults, or choose **Cancel** to keep your current settings.
Optimization keeps your
output and backup folders. History keeps its existing records and resets its
recording, privacy and retention preferences. Appearance also restores the
sign-in startup choice. On Windows, Integrations restores the defaults
for the Explorer menu and the installed CLI's user PATH entry. The MCP
configuration builder keeps the folders and options you entered.

Watched folders, Maintenance and About have no section reset. Watched folders
contains your folder configurations. Maintenance contains import, export and
reset actions, and About shows app information.

Settings are saved in `settings.toml` in the data folder:
`%APPDATA%\svelpix` on Windows, `$XDG_CONFIG_HOME/svelpix` (normally
`~/.config/svelpix`) on Linux and `~/Library/Application Support/svelpix` on
macOS. To use a different folder (for a portable setup or a test run), set
the environment variable `SVELPIX_CONFIG_DIR` to that folder before starting
the app; the settings file is then `<folder>\settings.toml`.

Each settings folder has its own app. Starting Svelpix again with the same
folder hands the files to the window already open; a different folder opens a
separate app that does not talk to the other one. Two parts of your account
exist only once, so an app with its own folder leaves them to the others: it
cannot change **Start at sign-in** (login), and it adds the Explorer menu only
when you turn the menu on and no other copy has one. A click in that menu goes
to the app of the copy that made it.

You can also pass files or folders on the command line, for example
`svelpix-desktop D:\Photos\Trip`. They are added to the queue as if you had
dropped them, and are optimized right away when *Auto-optimize* is on.

## Updates

The app checks the project's GitHub releases a few seconds after it starts
and then every 12 hours. Nothing about you or your files is sent (see
[PRIVACY.md](PRIVACY.md)). Turn it off in **Settings → Updates**; **Help →
Check for updates** and the button in Settings still work.

When a newer version exists, an **Update available** button appears in the title bar
and a dialog shows the release notes:

- **Install and restart** downloads the package for your installation, checks its
  SHA-256 checksum against the one published with the release (a package
  without a checksum, or with a different one, is refused) and installs it.
  The title-bar button shows the download progress; **Cancel** stops it.
- **Skip this version** hides the notice until a newer version comes out;
  **Later** closes the dialog for now.

How it installs depends on how you installed the app:

| Installation | Update |
| --- | --- |
| Windows installer (MSI) | The app closes, the new MSI runs with a progress window and the app starts again. |
| Windows portable ZIP | The app closes, the files are replaced (the old ones are restored if copying fails) and the app starts again. Your settings are not in the app folder and are kept. |
| Linux AppImage | The file is replaced; the new version starts after the app closes. After 1.0.0, AppImageUpdate and similar tools can update it too. |
| Linux `.deb`, `.rpm`, Arch package | Installed with the system package manager; you are asked for your password. |
| macOS app | The app bundle is replaced after the app closes; you are asked for your password only if the Applications folder is not writable for you. |
| Anything else (built from source, `cargo install`) | Only the release page is offered. |

The update waits while a batch is running: the dialog says so, and you install
once it has finished or you have stopped it. Watched folders start no batch
while an update downloads and installs; new images wait, and are processed if
the update is cancelled or fails. Downloads are kept in a temporary folder and
removed after the install or a day later.

## Backups and recovery

Turn on **Replace originals**. To review each batch first, leave
**Auto-optimize** off and click **Optimize and replace** when ready.
Turning on **Auto-optimize** in this mode starts the queued files immediately
and processes new files as you add them. No output folder is required.
Entering or leaving replacement mode, or changing the backup mode, turns
automatic replacement off. Otherwise the app restores replacement mode, the
backup mode and automatic replacement when it starts again, so files you
open later are replaced right away. Your preference for separate copies stays
unchanged.

Choose how to handle the original before starting the batch.

- **Back up to a folder** saves a verified copy in the local backups folder
  by default. Choose a different folder to store the originals under
  `svelpix-backups` there. Each replacement gets its own directory to avoid
  name collisions. The app remembers your folder choice.
- **Send a copy to the trash** first creates a verified local backup. Once
  the optimized file is verified, the app moves the backup to the system
  trash. Recover it from the trash before it is emptied. Restoring from the
  trash returns the copy to the backup area, separate from the optimized photo.
  If the trash refuses the move, check the location in the warning.
- **No backup** permanently replaces the original. The journal cannot
  restore it.

The comparison requires a retained backup. Changing the backup mode turns
off automatic replacement. Leaving replacement mode resets the choice to
folder backups. Unsigned copies remain disabled during replacement.

In desktop Settings, **Backup retention** can automatically remove eligible
replacement backups after a chosen number of days (0 to 3650; type a value or
use the − and + buttons or the arrow keys; it is saved as you change it). Set it
to 0 to keep backups forever. Importing a settings file always resets it to 0. Only completed entries whose backup and replaced file still match
their recorded hashes are eligible. Unfinished entries are kept.

The CLI equivalent is `svelpix optimize <folder> --replace --yes`. It keeps a verified
backup of each original in the `backups` folder next to the settings, and
`svelpix journal restore <entry>` puts it back (`svelpix journal list` shows the
entries). Backups stay until you remove them; `svelpix journal prune
--older-than-days 30 --yes` deletes those of replacements finished more than
30 days ago, after which they can no longer be restored.
If the app or the computer stops in the middle of a batch, the output folder
may contain a leftover `.svelpix-tmp-*` file, which you can delete. Files under
their final names are always complete and verified. See
[FILE_SAFETY.md](FILE_SAFETY.md).
