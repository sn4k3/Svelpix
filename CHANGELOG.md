# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.3.0] - 2027-01-01

SVG, ICO, ICNS and multi-page TIFF optimization, transparency in AVIF, TGA, QOI
and Netpbm sources, and Restore original in History.

### Added

- **Progress on the Windows taskbar.** During longer work the taskbar button
  shows how far it is, as Explorer does while copying, and its preview has
  **Pause**/**Resume** and **Stop** buttons; Stop asks first.
- **macOS icons (ICNS).** **Convert** and `export --format icns` create `.icns`
  files from a picture or an SVG, with the sizes 16 to 1024 pixels and the
  entries for Retina screens. An SVG with no size set is drawn at 1024 pixels
  for its icon. The app, command line, MCP server, watched folders and Explorer
  menu also optimize existing `.icns` files: the PNG pictures inside are
  recompressed without changing a pixel; JPEG 2000 and older pictures, names and
  variants are copied byte for byte, and a table of contents is updated to
  match. An icon with a location in a part that is only copied is skipped when
  **Remove location** is on. Replacing the icon inside a signed `.app` bundle
  breaks the app's signature, so optimize icons before the app is signed. `.icns`
  files cannot be converted or resized.
- **Watched folder formats.** Choose which image formats each folder processes.
  Files of an unticked format are left alone and stay out of history. Settings
  can still turn a format off across the app; watched folders no longer list
  those files as skipped.
- **AVIF with transparency.** Convert to AVIF keeps transparency exactly (8-bit
  alpha, up to 35.6 megapixels), and Auto and Compare formats offer AVIF for
  transparent images. Optimizing a transparent AVIF keeps its alpha image byte
  for byte.
- **SVG and SVGZ.** Optimize removes editor leftovers, comments and white
  space and shortens numbers; copies are compared element by element and drawn
  before they are accepted. Convert draws them at a chosen size. Nothing outside
  the file is read, and scripted files are not optimized. Numbers in
  `transform`, `viewBox` and position lists stay separated, as SVG 1.1
  requires.
- **ICO.** Lossless optimization that keeps every size, and **Convert** and
  `export --format ico` to create Windows icons. An SVG with no size set is
  drawn at 256 pixels for its icon, so it gets every size. Icons whose
  transparency mask takes one byte per pixel, as those of VS Code, Electron and
  Firefox do, are read too.
- **TGA, QOI and Netpbm** (PBM, PGM, PPM, PAM) as sources for Convert. The
  optimization queue skips them, and their comments are not copied.
- **Multi-page TIFF** optimization that keeps every page. Converting and
  resizing multi-page files is still refused.
- The reason codes `FONT_UNAVAILABLE`, `EXTERNAL_REFERENCE`, `ACTIVE_CONTENT`
  and `MULTIPLE_IMAGES_UNSUPPORTED`, and format switches for SVG, ICO, TGA, QOI
  and Netpbm in Settings, the CLI and MCP.
- **Restore original in History.** An entry whose original was replaced, and
  still has its backup, has a button and a menu item that put the original back
  after a question naming the file. A file changed since the replacement is left
  as it is, and a file replaced twice is undone newest first. Entries from
  earlier versions have the button only when the path and contents leave no
  doubt, and never in privacy mode.
- **Open with on Linux and macOS.** Svelpix is offered for every picture format
  it opens, not only JPEG, without becoming the default app.
- **Start at login on Linux and macOS.** Settings › Appearance offers
  **Off** (default), **Minimized** or **Hidden in the tray**, as on Windows. The
  uninstall script removes its entry.
- **Remove metadata and discard HDR for AI assistants.** MCP plan, optimize and
  export requests take `strip_metadata` and `discard_hdr`.
- **Transparency colour and unrecognised data on export.** `export
  --background` and `--drop-unknown-metadata`, and the MCP `background` and
  `drop_unknown_metadata` fields, for conversions.
- **Saved profiles in the command line and MCP server.** `--profile` and the
  MCP `profile` field take the name of a custom profile saved in the app, and
  `get_capabilities` lists them under `custom_profiles`.

### Changed

- **Folders and the Explorer menu now include SVG, ICO, ICNS (Mac icons), TGA,
  QOI and Netpbm files, and so do watched folders added from now on.** A folder
  batch or a watched folder with Replace originals can rewrite web assets and
  icons. Turn a format off in Settings to leave those files alone.
- **Watched folders you already have keep the formats 1.2.0 processed.** SVG,
  ICO, ICNS, TGA, QOI and Netpbm start unticked in them; tick them in the
  folder's settings to add them.
- Transparent AVIF files and multi-page TIFF files that were skipped before are
  now optimized, also by watched folders you already have.
- **About** lists the libraries behind the new formats, and a few others it
  left out. The **Components** box is now as tall as the **System** box and
  scrolls inside, with the mouse or the keyboard.

### Fixed

- A crash while processing one file now fails only that file and the batch goes
  on. If a whole batch stops unexpectedly, the app no longer stays "working"
  until restarted: what was not finished waits again.
- A desktop app started with its own settings folder (`SVELPIX_CONFIG_DIR`)
  runs separately instead of handing its files to the app already open, and
  leaves the sign-in entry and another copy's Explorer menu alone.
- The command line and MCP guides no longer say HEIC is unavailable on macOS
  and Linux.
- Recompressed PNG pictures no longer keep Apple's `iDOT` chunk, which then
  described image data that was gone; optimizing a file that still has such an
  outdated one removes it.
- Inspect counts every page of a multi-page TIFF in its size and compression
  figures, not only the first.
- **Remove metadata** now also removes the description, software, author,
  computer, date and copyright tags of TIFF files.
- The desktop app no longer draws a thumbnail for a TIFF the engine refuses; it
  used another decoder, without the engine's checks.
- Uninstalling on Windows also removes the right-click menu component and the
  small files Svelpix created in its local application data folder. Settings,
  history and backups are kept, as before.
- Optimize Ultra HDR JPEGs with an understated main-image size when the HDR data can be verified. Copies can keep HDR with a corrected index or use SDR only.
- Update the Linux `zbus` and `zvariant` dependencies to address RUSTSEC-2026-0740 and RUSTSEC-2026-0741, and remove the resolved RUSTSEC-2026-0724 audit exception.
- Update the Linux `zbus` and `zgvariant` dependencies to address RUSTSEC-2026-0751 and RUSTSEC-2026-0752.
- Pictures under 8 pixels a side convert and resize to lossy formats instead of
  failing with `DECODE_FAILED`. HEIC, which Windows cannot write that small,
  skips them with the new reason code `IMAGE_TOO_SMALL`.
- A PNG, TIFF or SVG with a C2PA Content Credential is now skipped with
  `CONTENT_CREDENTIALS`, as signed JPEG, HEIC and JPEG XL files are. Before,
  the copy kept a signature that no longer matched its data. With unsigned
  copies allowed, the copy has no credential. This includes a signed PNG inside
  an ICO or ICNS file, which was skipped as unknown data. Messages and
  settings now say Content Credential (C2PA signature), not camera credential.
- HEIC on Windows: when memory runs out, Microsoft's codecs can stop answering,
  and Svelpix waited for them forever. The file now fails with the new reason
  code `CODEC_NOT_RESPONDING`, after two minutes without progress while reading
  or five minutes while writing (more for large pictures), the batch goes on,
  and Cancel works during the wait.
- Lossy copies of pictures with a side under 16 pixels can no longer pass with
  visibly wrong colours: no red, green or blue value may move by more than 64
  of 255 levels. Some small copies are a little larger. Some tiny files that
  were optimized before are now left as they are, and some JPEG and WebP copies
  with sharp colour edges are now skipped.

## [1.2.0] - 2026-12-28

Watched folders in the desktop app, a tray icon, format comparison and Start
at Windows sign-in.

### Added

- **Compare formats** warns when a Windows HEIC copy may display different
  colours in other apps, and **Convert** shows the same warning on Windows when
  HEIC is selected.
- **Start at Windows sign-in** in Settings › Appearance offers **Off**
  (default), **Minimized** and **Hidden in the tray**. **When Svelpix starts**
  offers **Show the window**, **Minimized** and **Maximized**, replacing the
  separate **Start maximized** toggle. A sign-in launch follows only the
  sign-in choice, and a normal launch follows only the normal choice; turning
  off the tray icon switches sign-in from **Hidden in the tray** to
  **Minimized**. **Reset all settings**, **Reset appearance** and restoring the
  Appearance defaults turn sign-in startup off. Uninstalling removes the
  startup entry; updating keeps it.
- **Scrollbars** in Settings › Appearance lets you follow the system, always
  show scrollbars or show them while scrolling.
- **Restore section defaults** at the bottom of desktop Settings sections
  with preferences. The red icon button opens a confirmation prompt naming
  the section. Custom folders, profiles and saved records are kept.
- Maintenance marks import and reset actions in red and asks for confirmation
  before replacing or resetting settings.
- **Compare formats** for one image in Optimize or Convert, with file sizes,
  quality scores and before/after previews, under a thumbnail of the original
  image. Switch the profile to compare again, and send the image to Convert
  with the format you choose. The results are a table that starts with the
  smallest target size on top and also sorts by format, savings or score, with
  each row tinted by its size against the original. A gold star marks the
  original format, and a trophy marks the smallest copy.
- **Ko-fi** in the Help menu, under **Donate**.
- **Watched folders** in desktop Settings. Optimize incoming images while the
  app is open, minimized or hidden in the tray. Each folder has its own switch, output folder,
  profile and other Optimize settings, and can replace originals, with a
  backup, instead of writing copies.
- **Tray icon** on Windows, macOS (menu bar) and Linux, with a menu to open the
  window, pause watched folders, check for updates, open Settings and quit.
  Settings › Appearance can turn the icon off, close the window to the tray
  instead of quitting, and choose whether a normal launch shows the window,
  starts minimized or starts maximized.
- Profile dropdowns show each profile's icon.

### Fixed

- Watch mode recovers missed photos after notification overflows or watcher
  errors while respecting `--initial-scan`.
- Watch mode retries locked photos and finds photos inside folders added or
  moved into a recursively watched folder.
- Installing an update no longer cuts off a batch started while the update was
  downloading. The update waits for you to try again, and watched folders hold
  new images while it downloads and installs.
- File names in the Optimize and Convert lists stay on one line at small window
  sizes. A narrow window shows the format under the name.
- The bar for selected images wraps onto more lines in a narrow window instead
  of cutting off **Clear selection**.
- The Optimize and Convert list headers wrap in narrow windows so their import
  buttons stay visible.
- The Optimize and Convert lists keep rows visible at large interface scales.
- On Windows, screen readers name the Minimize, Maximize, Restore and Close
  buttons in the app's language.

## [1.1.0] - 2026-12-25

Size limits, names with placeholders, location removal, savings previews,
animated PNG and WebP, and a new settings window.

### Added

- Settings opens with a sidebar for its ten groups. The main window opens at
  1100 × 840 where space allows. Appearance can remember its size, open it
  maximized or show Optimize profiles in a dropdown, which a button beside
  **Optimization profile** also switches.
- **Resize**, **Largest file size** and **Replace originals** are highlighted
  while they differ from the default.
- Integrations offers Explorer and user PATH controls on Windows. The MCP
  configuration includes folder pickers and optional read and replacement
  permissions, and can use the command name once it is in PATH.
- New history keeps entries forever by default. Existing `retention_days`
  values remain unchanged.
- **Most photos at once** now offers 12 and 16 workers when the computer
  supports them.
- **Web & Sharing profile** (`web_sharing`, CLI `web-sharing`): SSIMULACRA2
  ≥ 70, below Maximum Compression (80), in the app, the Explorer menu, CLI and
  MCP. For copies to send or publish; fine detail can be lost, so keep the
  originals.
- **Optimize Svelpix copies again**, off by default. Processes copies that
  Svelpix already made when there is something to gain: a profile that
  compresses more, HDR to convert to SDR, metadata to remove or a new size.
  In a folder, a copy next to its original is still left out; add the copy
  itself to process it. The new copy gets the next number, such as
  `photo-svelpix001.jpg`. Removing HDR or
  metadata from a JPEG copy does not compress its pixels again. Stronger
  compression starts from the original when it is next to the copy or where
  the history recorded it, so quality is lost only once.
  Also `--reoptimize-copies` and `reoptimize_copies`.
- Convert between APNG, animated GIF and animated WebP. APNG copies use
  exact pixels and keep the shown timing. Auto chooses the smallest passing
  animation copy.
- vivo X200 Ultra photos without a gain map, such as 200 MP shots, are
  optimized. The camera settings and the album data after the image are kept
  byte for byte; **Remove camera debug data** and **Remove metadata** apply as
  usual. Resize and Convert still skip these photos while they have the album.
  Photos whose album another app removed, such as JPEGmini, work too when
  **Skip photos optimized by other apps** is off.
- Accept animated WebP files with an alpha hint and fully opaque frames.
- Same-format optimization for animated PNG and WebP. Copies keep the
  original frame rectangles, timing and loop count.
- The AppImage contains update information and is published with a `.zsync`
  file, so AppImageUpdate and similar tools can update it by downloading only
  the changed parts.
- **Largest file size.** Optimize and Convert can keep every copy under a
  size: choose from 100 KB to 25 MB, or enter your own in MB. Copies that are
  still larger get a lower quality, never fewer pixels, and a photo that would
  look clearly damaged is skipped (`SIZE_LIMIT_NOT_MET`). Also `--max-size` in the
  CLI and `max_bytes` in the MCP server.
- **Remove location.** Removes where photos were taken (GPS data and the place
  fields of XMP and IPTC) and keeps the camera, date, copyright and other
  metadata. Also `--strip-location` and `strip_location`.
- **Preview savings.** Shows how much the waiting files would save before
  anything is written, in Optimize and in Convert, and why files would get no
  copy.
- **Sizes of waiting files.** Files show their size as soon as they are added,
  and can be sorted by it.
- **Names with placeholders.** Copies can have a suffix such as `-{size}` or a
  whole name such as `{date}_{name}`. Placeholders cover the date
  and its parts, size, folder, profile, quality, score, both formats, camera,
  lens, ISO, aperture and focal length, and `{phone_name}` gives names such as
  `IMG_20260714_183005`. A date, folder, camera, lens or size that the original
  name already has is not repeated. The field has a menu of ready-made names.
  Also `--name` and `name_pattern`.

### Changed

- **Same folder** and **Same folder with suffix** are one choice, with a **Name
  or suffix** field below it. Suffixes you had set are kept.
- Finished files show how much space they saved next to the percentage, in
  Optimize and in Convert.
- The update dialog is larger and its release notes have a visible scrollbar.
- JPEG optimization needs fewer quality trials: scores pick the next quality,
  and the search stops when no re-encode can beat the lossless result. The
  chosen quality can differ slightly from 1.0.0 on some images.
- Converting to AVIF and JPEG XL, and optimizing files in those formats, needs
  fewer quality trials: the search starts near the usual answer, and
  optimization stops when no passing quality can save enough.

### Fixed

- Resized copies, and copies converted to JPEG, could be larger than needed:
  a cropped black and white photo was larger than the uncropped copy at the
  same quality. They are now repacked losslessly and the smaller file is kept.
- `svelpix validate` and `validate_image` rejected JPEG copies whose camera
  debug data was removed, which is the default when optimizing.
- The before/after preview was empty for some JPEG XL copies, mostly of
  screenshots and other images with repeated shapes, and for PNG and GIF files
  that Svelpix had already optimized.
- `?` in exclude patterns matches one character. It did not match letters such
  as `é`, so those files were not excluded (#10).

## [1.0.0] - 2026-12-23

First stable release.

### Added

- **Optimize tab.** The Queue tab is now called Optimize, next to Convert.
- **File Explorer menu on Windows.** Right-click images or folders to
  compress them with any profile, or convert them to any format and profile,
  without opening the app: a small window shows the progress. **Open in
  Svelpix** adds them to the Optimize or the Convert list instead, without
  starting. The menu has the same profiles, custom ones included, formats and
  language as the app. It is on by default with the installer, and **Settings →
  Explorer integration** turns it on or off, also for the portable ZIP. On
  Windows 11 it is under **Show more options**.
- **Inspect.** Shows a preview and everything an image file contains: properties, encoder
  and compression, EXIF, XMP, IPTC and ICC metadata, HDR and motion data, JPEG
  quantization and Huffman tables, and the file structure. Open it with Ctrl+I,
  from a row's right-click menu or from the File Explorer menu; rows,
  sections and the whole report can be copied. A photo with a location can be
  opened in Google Maps, Apple Maps, Bing Maps, OpenStreetMap, HERE WeGo or
  Yandex Maps. Double-click the preview to open the image with the default
  app, or right-click it to open it or show it in its folder.
- **Paste files.** Ctrl+V (Cmd+V) adds copied images and folders, or copied
  paths, to the Optimize or the Convert list.
- **No repeated files.** Files and folders that are still waiting in a list
  are not added to it again, and a file reached through several of the given
  files and folders is processed once, also in the CLI and the MCP server.
- **History actions and filter.** Right-click an entry to inspect or open the
  file, show it in its folder or copy its path, and list only optimized,
  converted, resized, skipped or failed files. Conversions and resized copies
  have their own result and sizes in the History tab, in Statistics and in
  `svelpix history list`; they were listed as cancelled. In Statistics every
  format now has a distinct color.
- **GIF XMP.** GIFs with an XMP packet (as Photoshop writes them) are
  optimized and converted instead of skipped as `UNKNOWN_AUXILIARY_DATA`.
  Optimizing keeps the XMP unless metadata is removed. Conversion carries it
  both ways: from GIF into the new format, animated WebP included, and from
  any source with XMP into GIF.
- **Animated GIF to WebP.** Convert turns an animated GIF into an animated
  WebP with the same frames, timing and looping, lossless or with lossy
  frames that meet the profile's SSIMULACRA2 minimum; Auto picks WebP for
  animated GIFs. Each copy is checked frame by frame by an independent
  decoder. The other way, an animated WebP converts to an animated GIF
  (Auto picks GIF): exact when frames have at most 256 colours, otherwise
  scored, with durations rounded to 10 ms.
- **Faster Auto for lossy sources.** For JPEG, HEIC, AVIF and lossy WebP
  or JPEG XL sources, Auto tries PNG and GIF only when no other format gave
  a copy, since they are always larger there.
- **High Compression profile** (`high_compression`, CLI `high-compression`):
  SSIMULACRA2 ≥ 85, between Balanced (90) and Maximum Compression (80), in
  the app, CLI and MCP. Lossless now heads both profile lists.
- **BigTIFF.** BigTIFF files (64-bit offsets) are optimized and written
  back as BigTIFF, with the same checks as classic TIFF, and can be
  converted to other formats. They were skipped before. TIFF copies that
  would pass 4 GiB are written as BigTIFF automatically.
- **Faster scoring and encoding.** Quality scoring uses AVX2 and FMA on
  Intel and AMD CPUs that have them, about 3 times faster with identical
  scores. Lossless WebP encodes photos about 20 times faster, for files up to
  1% larger. AVIF encodes in parallel tiles, for files up to 2% larger on the
  photos tested. Conversions and scored WebP, AVIF, JPEG XL and HEIC need
  fewer trial encodes to find the lowest quality that meets the profile.
- **Smaller AVIF and JPEG conversions.** AVIF copies are now 10-bit YCbCr
  instead of 8-bit RGB: on eight test photos they were 20% smaller at an
  SSIMULACRA2 score of 80 and 11% smaller at 90. With a built-in profile, JPEG
  copies also try halved colour resolution (4:2:0) and keep the smaller file
  that meets the score: 17% and 5% smaller on the same photos.
- **Quality per format.** A custom profile can give JPEG, WebP, AVIF, JPEG XL
  and HEIC a quality or adaptive range of their own, since every encoder has
  its own quality scale. The editor groups its settings accordingly.
- **List keys.** In the queue and the Convert list, the arrow keys, Home,
  End, Page Up and Page Down move the selection and scroll (Shift extends
  it), and Delete removes the selected rows after a confirmation.
- **Shared profiles.** Convert chooses from the queue's profiles, custom
  ones included, with its own selection. A custom profile's quality or
  adaptive range and its JPEG settings now apply to conversions too. The
  Convert *Lossless* switch became the Lossless profile; older settings are
  moved over, it is listed first, and choosing a target without lossless
  coding switches it to Maximum Quality. Convert shows the selected
  profile's quality range or settings. *Target format* and *Profile* have an
  (i) hint.
- **Format conversion.** A new Convert tool in the app, `--format` and
  `--lossless` in the CLI, and `convert` and `lossless` in MCP
  `export_images` write copies in another format, optionally cropped or
  resized in the same pass ([ADR 0018](docs/adr/0018-format-conversion.md)).
  PNG is always lossless; WebP and JPEG XL can be lossless or
  SSIMULACRA2-scored; JPEG, AVIF and HEIC are scored. ICC, EXIF and XMP
  carry over, orientation is applied to the pixels, and every write goes
  through the verified no-clobber writer. A source already in the target
  format skips with the new reason `CONVERSION_SAME_FORMAT`; transparent
  sources for JPEG, AVIF and HEIC skip with `CONVERSION_ALPHA_UNSUPPORTED`.
  MCP capabilities report lossless and alpha support per format.
- HEIC is a conversion target when the system HEVC encoder and decoder pass
  the availability probe.
- GIF is a conversion target (`gif`): up to 256 colours, exact when the
  image has no more, and on-or-off transparency. Partly transparent sources
  skip with `CONVERSION_ALPHA_UNSUPPORTED`, and sources with EXIF skip with
  `UNSUPPORTED_METADATA_LAYOUT` unless metadata removal is on. XMP is kept.
- **Auto (smallest)** (`auto`) converts each image to every supported format
  that can keep it, transparency included, and writes only the smallest
  accepted copy. The `auto_format` validation check lists every format's
  size or skip reason.
- Every Convert switch has a hint.
- Closing the window while optimizing, converting or installing an update
  asks first. **Close anyway** stops the work, keeps finished files and
  closes once nothing is left half-written.
- Convert writes next to the original by default (`photo.webp` beside
  `photo.jpg`), or with an editable suffix, or into another folder. It can
  copy the Optimize list's files and settings, and re-queue skipped rows with
  **Retry skipped**.
- Convert options in the app: **Convert HDR to SDR** (Ultra HDR and
  supported gain-map HEIF convert from their SDR base), **Replace
  transparency with a colour**, **Drop unrecognised metadata** (removes
  unrecognised JPEG APP segments, GIF application extensions, WebP chunks
  and JPEG XL boxes from an in-memory copy, which is then inspected with
  every usual rule; GIF loop settings are always kept and data after the
  image still skips) and **Only keep smaller files**.
- Statistics gains a Conversions card, and the history records the output
  format of each copy.
- Optimize and Convert lists have a Format column and sort ("PNG → WebP" for
  conversions).
- **More formats.** Besides JPEG, Svelpix now optimizes PNG (oxipng), GIF,
  WebP, TIFF, AVIF and JPEG XL. Lossless formats are recompressed without
  changing a pixel; lossy formats go through the same SSIMULACRA2 quality
  search as JPEG.
- **HEIC through the system codecs**, so no HEVC codec ships with Svelpix:
  Microsoft's HEIF and HEVC extensions on Windows, ImageIO on macOS, and the
  installed libheif with its libde265 and x265 plugins on Linux (the Linux
  packages recommend it). Without them, HEIC files are skipped with the new
  reason `CODEC_UNAVAILABLE`. iPhone files with the standard data reference
  and Samsung files whose trailer holds only capture info are accepted. On
  Windows, copies of full-range photos declare the source's colour matrix,
  because WIC keeps the coded values while declaring an unspecified one, and
  Samsung's BT.601 primaries are accepted for scoring. The macOS backend
  passes the HEIC tests on GitHub's hosted macOS 15 runner but has not been
  tried on a physical Mac or with real iPhone files.
- Every format, including plain JPEG, can be turned off in Settings, with
  `--disable-format <FORMAT>` or with `disabled_formats` in MCP. Turned-off
  formats are skipped with the new reason `FORMAT_DISABLED`.
- Format settings: PNG compression level (`--png-level`, `png_level`),
  AVIF encoder speed (`--avif-speed`, `avif_speed`) and JPEG XL effort
  (`--jxl-effort`, `jxl_effort`).
- Settings explain each format, and Computer use, Most photos at once and
  Interface size, in (i) hints instead of text under the option.
- The title bar shows the version next to the product name.
- About lists the codecs behind every format.
- Optimized PNG and GIF copies carry the same verified "Optimized by"
  comment as JPEG, and GIFs with comment extensions are now optimized
  instead of skipped. **Add optimization comment** in Settings (on by
  default), `--no-comment` in the CLI and `optimization_comment` in MCP
  turn the comment on or off for every format.
- Svelpix skips its own copies (`ALREADY_OPTIMIZED`) by their optimization
  comment too, also with history off or on another computer, unless the
  requested profile compresses harder than the recorded one.
- Statistics shows optimized files by format, from the local history. The
  history gains a format column; earlier entries get the format their method
  or file name shows.
- TIFF is a conversion target (`tiff`, `.tif` copies): lossless, 8- or
  16-bit grey or RGB with optional transparency, ICC, EXIF, GPS and XMP.
  Camera EXIF is carried and its embedded thumbnail is dropped. Grey TIFFs
  with transparency are now read too.
- BMP is a conversion source and target (`bmp`). Files ending in `.bmp` or
  `.dib` can be converted to any other format (core to V5 headers, palettes,
  RLE, bit fields and embedded ICC; anything unusual is skipped with a
  reason); the optimization queue skips them with `UNSUPPORTED_FORMAT`. BMP
  copies are 8-bit RGB, with transparency when needed, and skip with
  `UNSUPPORTED_METADATA_LAYOUT` when EXIF or XMP would be lost unless
  metadata removal is on. BMP can be turned off like the other formats.
- History in the app: search by file path, **Load more** in pages of 100,
  and the number of matching entries.
- **Backup retention** in Settings removes replacement backups after a
  chosen number of days (0 to 3650; 0, the default, keeps them forever).
  Only completed entries whose backup still matches are eligible. Importing
  a settings file always resets it to 0.
- A first libFuzzer campaign, recorded in [FUZZING](docs/FUZZING.md), and a
  `bmp` fuzz target.

### Changed

- **About** also lists the processor, memory in use and installed, and the
  graphics card with its driver, in the app and in **Copy information**.
- The product description now says Svelpix optimizes and converts images.
- Minimum savings default to 1% at any size (**and at least** **Any size**
  in the app, `--min-savings-kib 0` in the CLI, and MCP jobs), instead of 1%
  and 4 KiB. Saved app settings keep their value.
- Writing a copy that already exists retries deleting its temporary file,
  which a virus scanner can briefly hold open on Windows.
- Replace originals and resized copies work in every supported format, not
  only JPEG. Resizing uses Lanczos-3 in linear light and keeps colour
  profiles, orientation and metadata.
- Documentation, README and app text describe a multi-format optimizer.
- Settings list the formats in alphabetical order, and the profile hint
  shows lossy and lossless formats on separate lines.
- Copies larger than their source show the growth in the warning colour
  instead of a green "Saved 0%", and the savings bar shows for every saving.
- In the app, Convert always writes a copy by default, keeping the
  highest-quality encode when even it misses the quality target (lossy WebP
  on detailed photos) and reporting its score. Turn on **Only keep smaller
  files** to skip copies that are not smaller (`INSUFFICIENT_SAVINGS`). The
  CLI, MCP and stored export settings are unchanged.
- The Convert quality section is hidden whenever the output is lossless.
- With **Convert HDR to SDR** (`discard_hdr`), a JPEG whose gain map another
  tool removed but whose Ultra HDR metadata remains is treated as SDR: the
  stale MPF, ISO 21496-1 and XMP are dropped. Without it the file still
  skips.
- Statistics detail cards no longer clip at narrow widths.
- Windows package names no longer end in `-unsigned`
  (`svelpix-<version>-windows-x64.msi`, `-arm64.msi`, `.zip`). The builds
  are still not code-signed. The updater and install scripts find both the
  old and new names.
- `svelpix.exe` carries the same Windows version information (product name,
  version, publisher, copyright) as `svelpix-desktop.exe`.
- History times show in local time in the app and in `svelpix history`
  (JSON output stays UTC).
- The Convert format list is in alphabetical order, with Auto first. Auto
  never writes TIFF or BMP.
- Paths passed on the command line are made absolute before they reach an
  already-open window.

### Fixed

- Some images could not be converted to GIF, and some valid GIFs could not be
  converted or resized: they were skipped as `DECODE_FAILED` with "End-Code
  Not Found". Truncated GIFs are still refused.
- A damaged GIF whose image data ends too early no longer hangs the app. GIFs
  whose image data has no end code, or more pixels than the frame, are now
  skipped as `DECODE_FAILED` when optimizing too.
- Turning **Replace originals** on or off in the queue keeps the chosen
  backup (folder, trash or none) instead of resetting it to a folder.
- HEIC on macOS: ImageIO output (light level and mastering display hints on
  SDR files, a zero rotation, small pictures padded to the encoder's minimum
  size) and Apple hvcC with several PPS or declarative SEI units are
  accepted instead of skipped. A transfer SEI signalling PQ or HLG is
  reported as HDR.
- Windows builds install a pinned LLVM when the runner's `clang-cl` is too
  old for the MSVC standard library.
- Linux: the window stayed black on machines without a GPU (virtual
  machines, remote desktops, CI and the AppImage catalog test), where the
  only Vulkan driver is Mesa's software lavapipe. Without a GPU device the
  app now renders through OpenGL (llvmpipe) instead. Setting
  `VK_ICD_FILENAMES` or `VK_DRIVER_FILES` keeps your own Vulkan choice.
- MCP: the last progress notification of a job could be skipped when it
  finished between two updates; it now always reports the final count with
  the total.

## [0.1.1] - 2026-12-18

### Added

- Build provenance attestations for every release package
  (`gh attestation verify <file> -R sn4k3/Svelpix`).
- AppStream metadata in the Linux packages (DEB, RPM, Arch, AppImage), so
  software centres show a description, screenshots and links.
- The desktop app logs to the terminal; `SVELPIX_LOG=info` (or `RUST_LOG`)
  shows rendering and GPU details for bug reports.
- **Remove camera debug data**, on by default: removes only camera debug
  data such as Qualcomm `QTI Debug Metadata` and keeps all other metadata
  byte for byte. Turn it off in Settings, or use `--keep-debug-data`
  (`keep_debug_data` in the policy). Results report `debug_data_removed`.
- **Skip photos optimized by other apps**, on by default: photos that
  JPEGmini or jpeg-recompress already compressed (recognized by their
  signature comment) are skipped with the new reason
  `OPTIMIZED_BY_OTHER_TOOL`. Turn it off in Settings, or use
  `--include-externally-optimized` (`include_externally_optimized` in the
  policy).

### Changed

- A gain-map photo whose gain map was cut off (as JPEGmini does) is now
  reported as "the gain map is missing" instead of an MPF index error.
- README screenshots updated (queue and statistics added).

### Fixed

- Photos from Qualcomm-based phones that carry camera debug data
  (`QTI Debug Metadata`, often hundreds of KB) were skipped as
  `UNKNOWN_AUXILIARY_DATA`. A complete, self-consistent record is now
  recognized and removed by default (see Remove camera debug data above).
- `install.ps1` and `uninstall.ps1` ended with a non-zero exit code after a
  successful run when the WinGet package was not installed.
- The queue list now shows a scrollbar.
- Selecting files no longer moves the queue rows: the selection actions
  replace the column header instead of adding a row above it.

## [0.1.0] - 2026-12-18

First release. Everything below is new.

### Optimization engine

- Adaptive JPEG recompression: libjpeg-turbo decode, jpeg-encoder candidates and
  SSIMULACRA2 validation of every serialized candidate, with a quality search per
  profile that starts near the source quality estimated from its quantization tables
  (`estimated_quality`). Lossy candidates must also pass on the smoothest and most
  detailed regions of the photo. Butteraugli distance is reported as an informational
  secondary metric.
- Lossless JPEG transcoding (optimized Huffman tables, progressive) for the Lossless
  profile and as a candidate in every profile, accepted only when the decoded pixels
  are bit-identical.
- Colour: matrix/TRC ICC profiles are honored when scoring (wide-gamut photos are
  scored in linear sRGB); unusable profiles skip lossy profiles with
  `UNSUPPORTED_COLOR_PROFILE`.
- Streamed SSIMULACRA2 with bit-identical scores at about 32 bytes per pixel, and a
  working-memory budget per batch (default 8 GiB, `--memory-budget-mib`): each file
  reserves an estimate from its dimensions before decoding; files larger than the
  whole budget are skipped with `RESOURCE_LIMIT`.
- Custom profiles: fixed quality, or adaptive with a quality range (`adaptive`,
  `min_quality`) where the search finds the lowest quality that meets the profile's
  score.
- Resize rules for copies: built-in rules (web, email, Full HD, 4K UHD, 12 MP,
  square 1:1, portrait 4:5, wallpaper 16:9, print 3:2) and named custom rules with
  long edge, bounding box, megapixel limit, aspect-ratio centre crop and fixed or
  photo-following orientation. Photos that cannot be resized (gain map, motion photo,
  camera credentials, trailing data) are optimized at their original size and marked
  `not_resized`.
- Opt-in **Remove metadata** (`strip_metadata`) and **Compress as SDR**
  (`discard_hdr`), both off by default. The source is prepared first (ICC,
  orientation and any HDR or Motion Photo structure kept, or the gain map dropped),
  then inspected again under the same rules. Not exposed through MCP yet.

### Formats

- JPEG baseline and progressive, 8-bit, gray or YCbCr. A bounds-checked marker
  inventory detects HDR gain maps (Ultra HDR, MPF, ISO 21496-1, Adobe, Apple), Motion
  Photos, trailing data and unsupported JPEG variants; anything unsafe or unsupported
  is skipped with a reason code.
- Leading metadata (EXIF, ICC, XMP and others) is kept byte for byte, with a strict
  skip when the layout cannot be preserved.
- Ultra HDR v1 (JPEG_R) and ISO 21496-1 gain maps (the default output of Google's
  libultrahdr, checked against v2.0.2): the primary image is recompressed, the gain
  map kept byte for byte, the MPF index updated and the HDR rendition scored against
  the same threshold (`hdr_score`). XMP and ISO metadata must agree when both are
  present. Other gain-map variants are skipped.
- Motion Photo 1.0, Ultra HDR motion photos and strict MicroVideo v1: the video is kept
  byte for byte and re-verified. Other motion layouts are skipped with
  `UNSUPPORTED_MOTION_PHOTO`.
- vivo X200 Ultra photos: the MPF layout of the camera (including its variable gap
  after APP6) and the portrait blur re-editing album, validated stream by stream and
  kept byte for byte. Camera C2PA credentials are skipped unless unsigned copies are
  allowed.

### File safety

- Originals are never modified by default. Every write goes through one writer:
  temporary file in the destination, verification, no-clobber commit, collision
  renaming, containment checks and a check that the source did not change meanwhile.
- Copies next to each photo with a suffix (default `-svelpix`) or in a chosen folder.
  Earlier suffixed copies are not optimized again; a copy whose name already holds the
  same bytes is not written again (`IDENTICAL_OUTPUT_EXISTS`).
- Optional in-place replacement (desktop **Replace originals**, CLI
  `optimize --replace --yes`) with verified backups (folder, system trash or none), a
  SQLite journal, crash recovery and `svelpix journal list|recover|restore|prune`. One
  replacement at a time, a new backup folder per operation, link roots not followed,
  restores verified before overwriting. Omitting camera C2PA credentials when
  replacing has its own opt-in (`--unsigned-in-place`).
- Local history in SQLite: one entry per processed file with BLAKE3 fingerprints
  (`source_hash`, `output_hash`), results and validation; retention, privacy mode,
  `svelpix history stats|list|clear` and `--no-history`. Sources identical to an earlier
  output are skipped with `ALREADY_OPTIMIZED`.

### Desktop app

- GPUI app: drag and drop, add files or folders (also from the command line), a
  virtualized queue with search, filter, sort, multi-selection and a context menu,
  pause, cancel and clear, auto-optimize and restore of unfinished items after a
  restart. Only one window runs per user; later launches hand their files to it.
- Each optimized row shows its result: JPEG quality (with the SSIMULACRA2 score) or
  Lossless, and HDR, HDR → SDR or Not resized badges.
- Before/after comparison: side by side or with a slider, 1:1, fit, zoom and pan,
  upright from EXIF orientation and colour-managed for wide-gamut photos, with an
  option to maximize the window while comparing. Shortcuts 1, 0 and S.
- Statistics page (session and history results, lossless versus re-encoded with average quality and score, average and largest saving per photo, savings by month, top skip reasons) and History page, a Resize section and editor, and a custom profile
  editor.
- Settings (gear button or Ctrl+,): appearance, output, history, accessibility
  (interface size 75–200 %, high contrast, reduced motion), processing (computer use,
  workers, minimum savings, exclusion patterns), integrations (a copyable MCP
  configuration), updates, import/export and resets, and About with system details to
  copy. Ctrl pressed twice opens Quick settings.
- Help menu: user guide (F1), changelog, check for updates, GitHub forms for issues,
  questions, ideas, HDR samples and security reports, copy system information and open
  the settings folder. The bug report form opens with the version, platform (for example
  *Windows 11 Pro 24H2 (build 26100.4061)*, the Linux distribution and kernel, or the macOS
  version and build) and system report filled in (home folder shown as `~`).
- Keyboard: Ctrl+O, Ctrl+Shift+O, Ctrl+Enter, Ctrl+,, Esc and Ctrl+= / Ctrl+- / Ctrl+0;
  queue rows are reachable with Tab and open the comparison with Enter or Space.
  Notices appear as toasts that hide after 6 seconds.

### CLI

- `svelpix inspect`, `optimize` (`--dry-run`, JSON, JSON Lines, CSV), `export`
  (resized copies with presets and resize rules), `validate` (exit code 3 on failure),
  `benchmark`, `watch`, `history`, `journal`, `update` and `mcp serve`, with stable exit
  codes. Shared batch options: `--exclude`, `--min-savings-percent`,
  `--min-savings-kib`, `--resource-mode`, `--strip-metadata`, `--discard-hdr`;
  `--verbose` and `SVELPIX_LOG` diagnostics without paths or metadata.
- `SVELPIX_CONFIG_DIR` overrides the data folder (for portable use).

### MCP server

- Local server over stdio (`svelpix mcp serve --stdio`): `get_capabilities`,
  `inspect_image`, `plan_optimization` (dry run), `optimize_images`,
  `validate_image`, `export_images`, `get_job_status`, `get_job_results` (paged) and
  `cancel_job`. Read and write grants are denied by default; transforms need
  `confirm_transform`; retries are protected by idempotency keys; progress
  notifications when a call carries a progress token.

### Localization

- Fluent catalogs in 12 languages (English, Português (Portugal), Português (Brasil),
  Español, Français, Deutsch, Italiano, Nederlands, 日本語, 한국어, 简体中文, 繁體中文) for
  the app and the CLI help, with system language negotiation, locale-aware number
  formatting and the pseudo-locale `en-XA` for testing.

### Updates and distribution

- Update check against GitHub releases at start and every 12 hours (on by default,
  off in Settings → Updates or `[updates] check_automatically = false`); it is the
  app's only network request. *Install and restart* downloads the package matching the
  installation (MSI, portable ZIP, AppImage, deb, rpm, Arch package, macOS app),
  refuses it unless its SHA-256 matches the digest GitHub publishes or a `.sha256`
  file, and installs it. CLI: `svelpix update [--check] [--yes] [--prerelease]`.
- Windows x64 and ARM64: a per-user MSI for every language and a portable ZIP with a
  CycloneDX SBOM and SHA-256 checksums, built by the release workflow (unsigned;
  ARM64 not yet tested on hardware). WinGet manifests (`PTRTECH.Svelpix`) are
  generated and submitted after a release when the `WINGET_TOKEN` secret is set.
- Install and uninstall scripts: `scripts/install.ps1` (WinGet, or the MSI for x64/ARM64, or `-Portable`) and `scripts/install.sh` (deb, rpm, Arch, AppImage or the macOS app), each with a version choice (including downgrades), `list` and `list-changelog`, and a SHA-256 check of every download; `scripts/uninstall.ps1` and `scripts/uninstall.sh` remove every installation found and keep settings, history and backups.
- Publisher and copyright holder: PTRTECH, shown in NOTICE, About, the MSI and the
  Windows file properties.

### Development

- Cargo workspace with a pinned toolchain (Rust 1.100.1), identity from
  `branding.toml` with a branding check, cargo-fuzz targets for the parsers, Criterion
  benchmarks and a synthetic benchmark corpus, CI, security and release workflows,
  ADRs and documentation.
