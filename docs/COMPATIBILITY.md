# Compatibility matrix

Status as of version 1.3.0 ([changelog](../CHANGELOG.md)). "Skipped" means the
file is detected, reported with a reason code and left untouched. Nothing listed
as planned ships yet.

## Platforms

| Platform | Status | Evidence |
| --- | --- | --- |
| Windows 11 x64 (MSVC) | All tests pass; desktop app used manually | CI and local runs, see [TESTING.md](TESTING.md) |
| Windows 10 22H2 x64 (build 19045) | Install, update from 1.2.0, File Explorer menu and drag and drop checked by hand; HEIC and Start at Windows sign-in not checked; CI does not run Windows 10 | Manual run, 2026-12-31 |
| Windows 11 ARM64 | Cross-compiled from x64 (ZIP and MSI build and validate); not run on ARM64 hardware | Release workflow |
| Linux x64 and ARM64 | All tests pass, including the desktop; packages checked under Xvfb | CI on native runners, [TESTING.md](TESTING.md#desktop-packaging-checks) |
| macOS ARM64 (Apple Silicon) | All tests pass; desktop app not checked by hand | CI |
| macOS x64 | Cross-compiled; `svelpix --version` runs under Rosetta 2 | Release workflow |

## Formats and operations

| Input | Inspect | Optimize | Notes |
| --- | --- | --- | --- |
| JPEG baseline / extended / progressive, 8-bit, 1 or 3 components (YCbCr) | Yes | Yes: lossless transcode (all profiles) and lossy re-encode | Source chroma subsampling preserved |
| JPEG CMYK / YCCK (4 components) | Yes | Skipped: `UNSUPPORTED_JPEG_VARIANT` | |
| JPEG 12-bit, lossless, hierarchical, arithmetic-coded | Yes | Skipped: `UNSUPPORTED_JPEG_VARIANT` | |
| JPEG with Adobe APP14 transform 0 (RGB) or unusual sampling | Yes | Skipped: `UNSUPPORTED_JPEG_VARIANT` | |
| Ultra HDR / JPEG_R (two-image MPF, supported 8-bit gain map; parameters in `hdrgm` 1.0 XMP with a GContainer `Primary` + `GainMap` directory, in ISO 21496-1, or both in agreement; MPF may follow the image tables as libultrahdr writes it) | Yes | Optimized; gain map byte-for-byte, MPF retargeted, HDR rendition scored. An understated primary size can be repaired when the XMP directory and MPF index both locate a complete gain-map JPEG directly after the primary, ending at EOF. ISO-only output was cross-checked with libultrahdr v2.0.2 ([ADR 0016](adr/0016-ultra-hdr-gain-maps.md)). | Gate C |
| Other gain-map layouts (HDR base rendition, conflicting HDR metadata, Adobe or Apple without supported metadata, extra MPF images, invalid offsets or lengths, nonzero padding on the gain-map item, or unexplained bytes after the gain map) | Yes (detected) | Skipped: `UNSUPPORTED_HDR_VARIANT` with the specific reason | Gate C |
| Motion Photo 1.0 (Container directory with a `Primary` JPEG and one `MotionPhoto` MP4/QuickTime item, sizes matching the bytes after the image) | Yes | Optimized; video kept byte-for-byte after the image and verified ([ADR 0015](adr/0015-motion-photos.md)). Synthetic files only | Gate C |
| Ultra HDR Motion Photo (directory `Primary`, `GainMap` JPEG, `MotionPhoto` video; gain map and video ranges agreed by both parsers) | Yes | Optimized; gain map and video kept byte-for-byte, HDR rendition scored. Synthetic files only | Gate C |
| Legacy MicroVideo v1 (`MicroVideo="1"`, `MicroVideoVersion="1"`, offset equal to the bytes after the image, no Container directory) | Yes | Optimized; video and offset kept byte-for-byte. Synthetic files only | Gate C |
| Other motion layouts (other Micro Video variants, vendor trailers, inconsistent sizes) | Yes (detected) | Skipped: `UNSUPPORTED_MOTION_PHOTO` with the specific reason | Gate C |
| Qualcomm camera debug data (APP4 `QTI Debug Metadata` chunks right after the leading metadata, full 65,535-byte chunks except the last, total matching the length the record declares) | Yes | Optimized; removed by default (other metadata byte-for-byte), kept byte-for-byte with Remove camera debug data off / `--keep-debug-data`. Tested on one real phone photo | |
| JPEG already optimized by another tool (a comment starting with `Optimized by JPEGmini` or `Compressed by jpeg-recompress`) | Yes | Skipped: `OPTIMIZED_BY_OTHER_TOOL`, checked before every other rule; processed normally with Skip photos optimized by other apps off / `--include-externally-optimized` | |
| vivo X200 Ultra photo without a gain map (EXIF, APP6 camera settings, ICC, all six QTI chunks or none, and the short camera album v2200 or nothing after the image, nothing else but a comment) | Yes | Optimized; camera settings and album kept byte-for-byte. The QTI chunks are debug data: removed by default, kept with Remove camera debug data off / `--keep-debug-data`. Remove metadata drops them all. Resize and Convert skip it with `UNKNOWN_AUXILIARY_DATA` because they cannot keep the album; without an album, Resize keeps the camera settings and Convert needs **Drop unrecognised metadata** | |
| JPEG with unknown trailing bytes or unknown APPn segments (including QTI debug data that is split, incomplete or out of place) | Yes | Skipped: `UNKNOWN_AUXILIARY_DATA` | |
| JPEG with metadata after the frame header, or an incomplete ICC sequence | Yes | Skipped: `UNSUPPORTED_METADATA_LAYOUT` | |
| Static PNG | Yes | Lossless copies in all profiles | Full bit depth including alpha. By default, chunks outside IDAT are copied byte for byte, except Apple's `iDOT`: it maps where the old image data was split, so no rewritten PNG carries it. Stripping removes `tEXt`, `zTXt`, `iTXt` and `tIME` and reduces `eXIf` to a single orientation tag for values 2–8. Otherwise it removes `eXIf`. A [Content Credential](#content-credentials) (`caBX`) requires an unsigned-copy opt-in. |
| Animated PNG (APNG, `.png` or `.apng`) | Yes | Lossless copies in all profiles | Every frame and the default image keep their full-depth samples. Frame rectangles, timing, blending, disposal and loop count are preserved. Metadata follows the static PNG rules. |
| GIF (still or animated) | Yes | Lossless copies in all profiles | Palettes, transparency, disposal, timing, looping and comments are preserved; strip removes the comments. Plain text, XMP and other unsupported extensions result in `UNKNOWN_AUXILIARY_DATA`. |
| Static WebP (VP8L) | Yes | Exact RGBA in every profile | Includes RGB under transparent pixels. ICCP is always retained. For both VP8L and VP8, stripping drops XMP and reduces EXIF to a single orientation tag for values 2–8. Otherwise it removes EXIF. |
| Static WebP (VP8) | Yes | Scored profiles only | JPEG score thresholds and candidate budgets, exact alpha. Lossless skips with `UNSUPPORTED_OPERATION`. |
| Animated WebP | Yes | Exact VP8L frames and scored VP8 frames | VP8 scoring uses every displayed canvas. Alpha, frame rectangles, timing, blending, disposal and loop count are preserved. Lossless keeps VP8 frames as stored and requires at least one VP8L frame. Metadata follows the static WebP rules. Unknown chunks cause `UNKNOWN_AUXILIARY_DATA`. |
| BMP (`.bmp`, `.dib`) | Yes | Conversion only; the optimization queue skips it with `UNSUPPORTED_FORMAT` | Core, info, V2 to V5 headers; 1-, 4- and 8-bit palettes, RLE4, RLE8, 16-bit (555, 565 or bit fields), 24- and 32-bit (alpha only with an alpha mask); bottom-up or top-down; embedded V5 ICC. Linked profiles, JPEG or PNG compression, out-of-range palette indexes and trailing data are skipped. |
| Classic TIFF and BigTIFF, one image | Yes | Single-image 8/16-bit unsigned grayscale, RGB, unassociated grayscale alpha, RGBA and palette, strips or tiles | Writes Deflate strips in source byte order with or without horizontal prediction; a BigTIFF stays a BigTIFF (LONG8 strip offsets). BigTIFF is also a conversion source; its EXIF is carried as classic TIFF, and 64-bit values in carried tags skip with `UNSUPPORTED_METADATA_LAYOUT`. Checks exact samples and retained tag values, including relocated EXIF and GPS. Stripping removes EXIF and GPS directories and XMP, IPTC and Photoshop tags. Orientation, ICC and image tags are retained. |
| Multi-page TIFF and BigTIFF | Yes | Lossless in every profile, page by page | Every page is kept, in order, in the source's byte order and variant. A 1-bit page is rewritten as Group 4 or Deflate and an 8/16-bit page as Deflate only when that is smaller and decodes to the same samples; every other page (JPEG, Group 3, JBIG, CMYK, reversed fill order and anything else not decoded) keeps its strips or tiles byte for byte. Stripping metadata and removing location act on every page. Up to 10,000 pages, 512 MiB and four billion pixels in total. Converting, resizing and comparing formats refuse multi-page files, so no page is ever dropped. |
| Other TIFF layouts | Detected | DNG skips with `UNSUPPORTED_OPERATION` | MakerNote, SubIFDs, old-style JPEG compression, JPEG compression in a single-image file, uncertain offsets (including LONG8 values of unknown tags), counts beyond 32 bits and unaccounted or overlapping data skip with `UNSUPPORTED_METADATA_LAYOUT`. In a multi-page file, the header an appended page brought with it (as Pillow writes them) is accepted when it lies directly ahead of that page and points at its directory; it is not carried into the copy. |
| Static AVIF | Yes | Scored profiles for supported SDR primary images | Keeps bit depth, subsampling, range, colour signalling and image transforms. Preserves EXIF, XMP and ICC by default. Stripping drops XMP and keeps only non-default EXIF orientation. |
| AVIF with transparency | Yes | Scored profiles; the alpha image is kept byte for byte and only the colour is re-encoded | One straight (not premultiplied) alpha image of the same size and depth, full range. Colour under fully transparent pixels does not count in the score. It cannot be resized in its own format (`UNSUPPORTED_OPERATION`). |
| Other AVIF layouts | Detected | Skipped | Premultiplied alpha, alpha of another size, depth or range or with its own colour description or transforms, depth maps, derived images, sequences, thumbnails, multiple images and unsupported extent layouts are skipped. PQ/HLG and gain maps use `UNSUPPORTED_HDR_VARIANT`. Unknown boxes or properties use `UNKNOWN_AUXILIARY_DATA`. Unsupported colour and coding layouts are skipped, including film-grain signalling, noncontiguous item extents, configuration OBUs in `av1C`, and dimensions above 8192 on either axis. AVIF preview also skips container rotation, mirroring, crop and pixel-aspect transforms. Optimization preserves these properties. |
| Static JPEG XL | Yes | Exact modular or scored VarDCT, in bare or boxed form | Keeps ICC, EXIF and XMP by default. Stripping removes XMP and keeps only non-default EXIF orientation. JUMBF requires an unsigned-copy opt-in. |
| Other JPEG XL layouts | Detected | Skipped | JPEG reconstruction, animation, HDR, preview frames, patches, layered frames, unsupported extra channels, floating-point samples, and codestream orientation or intrinsic size are refused. Unknown boxes are skipped. |
| SVG and SVGZ (`.svg`, `.svgz`; found by content) | Yes | Yes: see [SVG](#svg) | Up to 16 MiB (64 MiB inflated), UTF-8. |
| ICO (`.ico`) | Yes | Lossless in every profile: see [ICO](#ico) | Converting from an icon is refused with `MULTIPLE_IMAGES_UNSUPPORTED`. Cursors are not recognized. |
| ICNS (`.icns`) | Yes | Lossless in every profile: see [ICNS](#icns) | Converting from an icon is refused with `MULTIPLE_IMAGES_UNSUPPORTED`. |
| TGA (`.tga`) | Yes | Conversion only; the optimization queue skips it with `UNSUPPORTED_FORMAT` | Colour-mapped, true-colour and grayscale, raw or run-length, 8 to 32 bits, all four origins. TGA has no signature, so a file needs a TGA 2.0 footer or a header consistent with its length. Skipped: premultiplied or ambiguous alpha, a developer area, a declared gamma and data after the picture. The image ID and the extension area's text (author, comments, dates) are not carried into copies. |
| QOI (`.qoi`) | Yes | Conversion only | Skipped: the all-channels-linear colour space (`UNSUPPORTED_OPERATION`), which Pillow declares unless told otherwise, a wrong end marker and data after it. |
| Netpbm (`.ppm`, `.pgm`, `.pbm`, `.pnm`, `.pam`) | Yes | Conversion only | `P1` to `P7` with a largest value of 1, 255 or 65535 (others: `UNSUPPORTED_OPERATION`). PFM is not recognized. A file holding several images is skipped with `MULTIPLE_IMAGES_UNSUPPORTED`. Comments are not carried into copies. |
| HEIF/HEIC | Yes | Scored, with the system codecs: Microsoft HEIF Image Extensions and HEVC Video Extensions on Windows, ImageIO on macOS, libheif with its libde265 and x265 plugins on Linux | Supported 8-bit 4:2:0 HEVC stills and equal-sized tile grids. Preserves EXIF, XMP, ICC, image transforms, thumbnails, grid references and Samsung capture info (time, mobile country code, camera mode). Strip keeps only non-default EXIF orientation. C2PA requires the unsigned-copy opt-in. |
| Other HEIF layouts | Detected | Skipped | Sequences, depth and other auxiliary images, PQ/HLG, unsupported HEVC sample or colour signalling, Samsung trailers with other entries (such as motion photos), external data references, and unknown metadata. Supported Apple HDR gain maps and their linked HDR metadata can be discarded to score the SDR base. |
| Any disabled format, including JPEG | Format recognized | Skipped with `FORMAT_DISABLED` | Format switches default to on and take precedence over container and codec checks. |
| Files larger than 512 MiB or above 268 megapixels | Yes | Skipped: `RESOURCE_LIMIT` | Default limits |

JPEG XL files are processed one at a time. Each briefly uses every processor,
even in Quiet mode. Other formats can continue processing during a JPEG XL job.

Some iPhone HEIC photos use a grid of HEVC tiles. The engine scores the composed
image and preserves the grid and its tile references. Photos whose HEVC or
colour signalling the system encoder cannot reproduce are skipped. This layout
has been tested with tiles generated by WIC on Windows and by libheif on Linux,
and with real iPhone and Samsung photos on Windows. The macOS backend has not
run on a Mac yet. Desktop previews have not been verified by hand.

On Linux, the encoder is asked for the source’s colour primaries, transfer,
matrix and range, so the output can match. WIC and ImageIO choose their own
signalling.

For every replaced HEIC tile, the encoder’s output must declare the same YCbCr matrix
and range as the source. The item’s `nclx` takes precedence over HEVC VUI.
An unspecified value matches only an unspecified value. This check also applies
when an RGB ICC profile is present. A mismatch reports `UNSUPPORTED_COLOR_PROFILE`.

Windows is the exception. Measured, the WIC HEVC encoder converts RGB with
BT.709 full range but declares an unspecified matrix, and the WIC decoder
converts with BT.709 whatever matrix the file declares (it follows only the
range). A WIC decode and encode therefore keep the coded YCbCr values of any
full-range source, so the output declares the source’s own primaries, transfer
and matrix (iPhone photos declare BT.601, Samsung photos BT.601 primaries and
matrix). Limited-range sources are still skipped. Saturated colours that are
valid in the source’s matrix but outside BT.709 RGB are clipped. The score on
Windows cannot see that clipping, because it decodes both images the same way.

The phones’ hardware encoders compress far better than the WIC encoder. On
real iPhone and Samsung photos, WIC’s output was two to three times larger than
the original even at quality 90, so these photos are usually skipped with
`QUALITY_THRESHOLD_NOT_MET`. Resized HEIC copies are still written through the
system codec.

## Format capabilities

| Format | Lossless path | Scored path | Important limits |
| --- | --- | --- | --- |
| <a name="format-jpeg"></a>JPEG | Yes | Yes | Compatible 8-bit JPEG. Supports specific Ultra HDR and Motion Photo layouts. |
| <a name="format-png"></a>PNG | Yes | | Still images. Optimization level 2 by default (0–6). |
| <a name="format-gif"></a>GIF | Yes | | Frames, timing, palettes and comments are preserved. Unknown extensions are skipped. |
| <a name="format-webp"></a>WebP | VP8L | VP8 | Still images. Encoder method is fixed at 6. |
| <a name="format-tiff"></a>TIFF | Yes | | Supported classic TIFF and BigTIFF, single-image and multi-page. DNG/RAW and unsafe metadata layouts are skipped. |
| <a name="format-avif"></a>AVIF | | Yes | Supported SDR still images, with or without transparency. Speed 8 by default (0–10). Colour copies made by conversion are 10-bit 4:4:4. |
| <a name="format-jpeg-xl"></a>JPEG XL | Modular | VarDCT | Still SDR images. Effort defaults to 9 for lossless and 7 for lossy (1–10). |
| <a name="format-heic"></a>HEIC | | Yes | System codecs: Microsoft’s HEIF and HEVC Store codecs on Windows, ImageIO on macOS, libheif on Linux. Supported stills and tile grids. |
| <a name="format-svg"></a>SVG | Exact numbers | Rounded numbers where safe | Editor leftovers, comments, white space and number spelling. |
| <a name="format-ico"></a>ICO | Yes | | The pictures inside the icon. |
| <a name="format-icns"></a>ICNS | Yes | | The PNG pictures inside a macOS icon. |

See the detailed rows above for variant handling, metadata guarantees and
skip reasons. Format settings affect the encoder only. Preservation, quality
and minimum-savings checks still apply.

HEIC format conversion requires a working system encoder and decoder. It
writes scored 8-bit RGB and skips sources carrying alpha. RGB ICC, EXIF and
XMP are carried in the HEIF container. If requested metadata cannot be
preserved, conversion skips the file and reports the affected fields. On
Windows, the WIC HEVC encoder converts RGB with BT.709 full range but
declares an unspecified colour matrix, so other viewers that assume a
different matrix (such as BT.601) may display different colours.

| Conversion target | Copy |
| --- | --- |
| TIFF (`.tif`) | Lossless little-endian classic TIFF with Deflate, or BigTIFF when the copy would pass 4 GiB, and optional horizontal prediction. Supports 8- and 16-bit grayscale or RGB with optional unassociated alpha, ICC, EXIF, GPS and XMP. Orientation is set to 1. Excluded from Auto. |
| Animated WebP (`.webp`) | From GIF or APNG at the original size. The smallest passing copy wins. Lossy copies must keep alpha exact and meet the SSIMULACRA2 target on every canvas. |
| Animated GIF (`.gif`) | From WebP or APNG at the original size. Up to 256 colours per frame, with exact or scored canvases. Use a background colour for partial transparency. XMP is carried. EXIF requires metadata stripping, and non-sRGB profiles cause a skip. |
| Animated PNG (`.png`) | From GIF or WebP at the original size. Displays the exact pixels and delays. Uses indexed colour for up to 256 RGBA colours across the animation, then RGB or RGBA. Carries supported ICC, EXIF and XMP. |
| AVIF with transparency (`.avif`) | Colour is scored as for opaque AVIF; transparency is stored losslessly and checked sample for sample. The source's alpha must be exact 8-bit values (every 16-bit value a multiple of 257), otherwise `CONVERSION_ALPHA_UNSUPPORTED`; an image that is opaque everywhere gets no alpha image. Up to 35.6 megapixels (`RESOURCE_LIMIT`). The lossless alpha image can make a copy larger than the PNG it came from. |
| ICO (`.ico`) | The sizes 256, 128, 64, 48, 32, 24 and 16 that are not larger than the picture's long side; smaller than 16 pixels is skipped. A picture that is not square is centred on a transparent square. 256 is stored as PNG and the others as 32-bit bitmaps with a mask, each resampled from the source. ICC colours are rendered into sRGB. EXIF and XMP cannot be carried, so they cause a skip unless metadata is stripped. Animations are skipped with `MULTIPLE_IMAGES_UNSUPPORTED`. Excluded from Auto and Compare formats. |
| ICNS (`.icns`) | A macOS icon: see [ICNS](#icns). Excluded from Auto and Compare formats. |
| BMP (`.bmp`) | Lossless 8-bit copy: 24-bit RGB, or 32-bit with an alpha mask (V5 header) for transparency. 16-bit sources are rounded to 8 bits. Non-sRGB ICC profiles are embedded; EXIF and XMP cannot be carried, so they cause a skip unless metadata is stripped. Excluded from Auto. |

APNG sources with a hidden default image are skipped with
`UNSUPPORTED_OPERATION`. APNG delays are rounded cumulatively to 1 ms for
WebP and 10 ms for GIF. Rounding keeps delays on the same side of the
10 ms browser threshold. An unrepresentable play count causes a skip.
Lossless conversion of a 16-bit APNG requires every composited sample to
map exactly to 8 bits.

Resizing animations and converting them to other formats are refused with
`UNSUPPORTED_OPERATION`. Optimization and conversion skip animations over one
billion pixels across all frame canvases. Lossy WebP search has a limit of
150 million.

## Content Credentials

A C2PA Content Credential signs the file as it is, so rewriting the file would
leave a signature that no longer matches. Where Svelpix can rewrite a file that
carries one, it skips the file (`CONTENT_CREDENTIALS`) unless unsigned copies
are allowed, and the copy then has no credential:

| Format | Where the credential is |
| --- | --- |
| JPEG | The recognized vivo camera manifest (APP11) |
| PNG and APNG | `caBX` chunk, also in a picture inside an ICO or ICNS file |
| TIFF | Tag 52545 |
| SVG and SVGZ | `c2pa:manifest` element |
| JPEG XL and HEIC | `jumb` box or item |

Other JPEG manifests, and credentials in GIF, WebP, AVIF or a HEIF `uuid` box,
are unknown data: the file is skipped whether or not unsigned copies are
allowed. A file that is not rewritten keeps its credential. Svelpix does not
read, check or create signatures.

## SVG

**Optimizing** edits the original text: what is not named here stays byte for
byte. It removes comments (ones that mention a copyright or licence stay),
drawing programs' own elements and attributes (Inkscape, Sodipodi, Sketch,
Adobe Illustrator, Figma, CorelDRAW, Vectornator and Serif), white space between
elements and, with **Strip metadata**, `<metadata>` and every comment. Numbers
are written shorter without changing their value. Every profile except
**Lossless** also rounds coordinates, to within 1/20 of a pixel of a 4096 pixel
rendering, in documents without text, animation or complex CSS.

A copy is accepted after an independent element-by-element comparison and after
drawing both files at their own size and at 2048 pixels. Exact copies must draw
identical pixels; rounded ones may differ slightly on edges. The renderer is not
a browser, so the element comparison is the main guarantee. A document it cannot
draw (an external reference, a missing font) is optimized with exact numbers on
that comparison alone.

A document is left alone when a browser could match its styles differently
afterwards: with a style sheet from outside it (`EXTERNAL_REFERENCE`), or with
selectors that depend on what is beside or inside an element, such as
`:nth-child`, `:empty` or `+` (`UNSUPPORTED_OPERATION`).

**Converting** renders at the document's `width` and `height`, or its `viewBox`.
The size rules set the render size and may **enlarge** it; this is the one case
where a copy is larger than its source. The result is 8-bit sRGB, and creator,
rights and licence statements are carried as XMP unless metadata is stripped.
Conversion skips a file rather than draw something else: scripts or animation,
animated embedded pictures included (`ACTIVE_CONTENT`), external pictures, fonts or style sheets
(`EXTERNAL_REFERENCE`), a font or glyph that is not installed
(`FONT_UNAVAILABLE`), and `foreignObject`, content that requires XHTML or
MathML, other elements or CSS the renderer ignores, or a document without a
size (`UNSUPPORTED_OPERATION`). A `foreignObject` that requires an extension
no browser has, as Adobe Illustrator writes it, is left out as browsers leave it
out. An enlarged drawing keeps to the pixel limit (`RESOURCE_LIMIT`). Text is drawn
with this computer's fonts, so results with text differ between computers. For
an icon with every size, set the long edge to at least 256 pixels.

**Limits and skips.** Nothing outside the file is ever read. A DOCTYPE with its
own declarations is refused (some Adobe Illustrator exports), as are more than
128 nesting levels, 200,000 elements, 256 filters, 50,000 characters of drawn
text, reference loops or chains over 32, and references that expand into too
much work (`RESOURCE_LIMIT`). Scripted files are not optimized. Embedded pictures
are kept as they are; when location or metadata removal is on and one names a
location, or cannot be read to check, the file is skipped.

## ICO

**Optimizing** is lossless in every profile and keeps the number, order and
directory fields of the pictures. PNG pictures are recompressed without changing
their colour type or depth, because Windows expects 32-bit ones. A 256×256
32-bit bitmap becomes PNG when its mask agrees with its transparency, the
masked pixels are black and the result is smaller. Smaller bitmaps stay byte for byte. Up to 256 pictures,
32 MiB and 8 million pixels in total, PNG pictures up to 1024 pixels a side.
Three deviations are accepted, and the entry is kept byte for byte. Pillow
writes two: a 32-bit bitmap with no mask whose alpha channel is in use, and a
1, 4, 8 or 24-bit bitmap followed by a longer mask than it needs, all zeros.
The third is in the icons of VS Code, Electron and Firefox: a 32-bit bitmap
with its alpha channel in use, followed by one zero byte per pixel instead of
the one-bit mask, with an image size that counts those bytes.

Skipped: cursors, overlapping or trailing data, other bitmaps with a missing,
short or oversized mask (Pillow writes a short one when the largest size it
lists is 16, 24 or 48), compressed or 16-bit bitmaps, newer bitmap headers and
unknown PNG chunks. A PNG picture with a
[Content Credential](#content-credentials) is handled as a signed PNG.

## ICNS

**Optimizing** is lossless in every profile. PNG pictures are recompressed
without changing their colour type, depth or chunks (Apple's `iDOT` is dropped, as
in any PNG). Every other entry is copied
byte for byte: JPEG 2000 pictures (which are not decoded), the old RGB, ARGB,
mask and 1-bit pictures, names, the property list, the dark and selected
variants and unknown types. Entries keep their order, and a table of contents,
when there is one, is updated to match. Up to 256 entries and 32 MiB, PNG
pictures up to 1024 pixels a side and 8 million pixels in total.

Skipped: lengths that do not add up, data after the end of the file, a table of
contents that lists other entries, PNG pictures that are damaged, animated, HDR
or hold unknown chunks, and, with **Remove location** on, a location or
unreadable metadata in a part that is only copied. **Remove metadata** acts on
the PNG pictures only. The preview shows the largest PNG picture; an icon
without one has no preview.

Replacing the icon inside a signed `.app` bundle breaks the app's signature.
Optimize icons before the app is signed.

A macOS icon is **created** from a picture or an SVG. It holds the sizes 16, 32, 64, 128, 256, 512 and 1024 pixels that are not
larger than the picture's long side, with the entries for Retina screens, so a
picture is never enlarged and one smaller than 16 pixels is skipped. A picture
that is not square is centred on a transparent square. The 16 and 32 pixel
entries are RGB with a mask (`is32`, `s8mk`, `il32`, `l8mk`); the others are
PNG (`ic07` to `ic14`). ICC colours are rendered into sRGB. EXIF and XMP cannot
be carried, so they cause a skip unless metadata is stripped. Animations are
skipped with `MULTIPLE_IMAGES_UNSUPPORTED`.

The icons are meant for macOS 10.13 and later. They have been checked with other
programs, not on a Mac ([ADR 0023](adr/0023-icns.md)).

## Resizing

Resized copies keep the source format. Crops and size limits are applied in
the displayed orientation (EXIF orientation, or irot for HEIC), and images
are never enlarged. Pixels are resampled with Lanczos-3 in linear light, with
colour weighted by alpha so transparent areas never bleed into edges. AVIF
planes are resampled in their coded YCbCr values.

| Format | Resized copy |
| --- | --- |
| JPEG | Re-encoded at the lowest quality that meets the SSIMULACRA2 target. The metadata prefix is kept byte for byte. Ultra HDR and Motion Photos are skipped. |
| PNG | Lossless at the source depth (8 or 16 bits). Colour, text, time, density and `eXIf` chunks are kept. `bKGD`, `sBIT` and `hIST` describe the old layout and are dropped. |
| TIFF | Lossless at the source depth, with the same tags and EXIF/GPS directories. Palette, white-is-zero and premultiplied-alpha images are skipped. |
| WebP | VP8L stays lossless and exact; VP8 meets the SSIMULACRA2 target with exact alpha. The colour profile and metadata are kept. |
| GIF | Single-frame images only. The copy gets a new palette of up to 256 colours and must meet the SSIMULACRA2 target. Animations are skipped. |
| AVIF | Meets the SSIMULACRA2 target with the source's colour signalling and metadata. Images with irot, imir, clap or pasp, and images with transparency, are skipped. |
| JPEG XL | Lossless sources stay exact at their depth; lossy ones meet the SSIMULACRA2 target. Boxes are kept. |
| HEIC | The system codec encodes the copy; the colour property, rotation, mirroring and EXIF/XMP are kept. Thumbnails and gain maps are left out. Images with clap or pasp are skipped. |

SVG, ICO and ICNS files are not resized in their own format, and neither are
multi-page TIFF files. Convert an SVG at the size you want instead; with no size
set, an SVG converted to ICO is drawn at 256 pixels on its long edge and one
converted to ICNS at 1024.

With **Strip metadata**, resized copies keep only the colour profile and the
display orientation. EXIF dimension tags still describe the source.

## Tiny pictures

SSIMULACRA2 needs 8 pixels a side. A smaller picture is scored on a copy with
every pixel repeated until its short side reaches 8, and is then judged like
any other picture that small.

With a side under 16 pixels the metric has few of its six scales and averages
over so few pixels that a clearly wrong one still scores above the targets. So
a lossy copy of such a picture must also keep its colours: no pixel may have a
red, green or blue value more than 64 of 255 levels from the original's. A copy
that does gets the next higher quality, and when none keeps the colours the
file is skipped with `QUALITY_THRESHOLD_NOT_MET`. Small JPEG and WebP copies
that store colour at half resolution are the ones most often refused. The
score shown is still SSIMULACRA2's. With a size limit or **Always convert**, a
copy kept without its colours says so in its `perceptual_fidelity` check.

## Tested devices

Real photos supplied by the owner, used locally only (not committed, not
published). Results are for the listed files only; other firmware, camera
modes or settings may differ and stay skipped until tested.

| Device | Firmware / camera | Files (2026-11-29 captures) | Result (2026-12-14, Balanced) |
| --- | --- | --- | --- |
| vivo X200 Ultra (project PD2454) | Camera album metadata version 2200, and the portrait-mode album that keeps the depth data and the unblurred original for re-editing the blur (kept byte for byte); EXIF has no Software tag | 22 Ultra HDR photos with a C2PA manifest | Skipped by default: `CONTENT_CREDENTIALS` (recompression would invalidate the camera's signature). `--unsigned-copies` or the matching setting allows optimized copies without it; `--replace --unsigned-in-place` or the separate replacement setting allows replacing the original without it. |
| | | 3 Ultra HDR photos without C2PA | Optimized, 9.5–14.9 % smaller. RGB gain map (1.1–2.0 MB) and the 511-byte camera trailer byte-identical; MPF primary size (written about 1,160 bytes short by the camera) corrected in the output. Independent Python/Pillow check: gain map starts at the new end of image, both images decode. |
| | | 1 panorama (13 MB, already processed by JPEGmini, camera APP6 text record) | Optimized, 5.2 % smaller; camera record kept byte-for-byte. |
| | High-resolution modes | 7 photos of 200.5 MP and 2 of 50.3 MP without a gain map (2026-12-25 captures) | Dry run only (2026-12-25): all would be optimized, 4.7–10.9 % smaller with a lossless transcode. No copies were written. See [BENCHMARKS](BENCHMARKS.md#real-200-mp-photos-2026-12-25). |

Originals were hash-checked before and after and are unchanged. No Motion
Photos were in the sample set. Pixel, Samsung and iPhone files have not been
tested.

## Profiles

| Profile | Status |
| --- | --- |
| Lossless (2 transcodes; output must decode to bit-identical pixels) | Implemented |
| Maximum quality (lossless candidates + SSIMULACRA2 ≥ 95, up to 14 re-encodes) | Implemented |
| Balanced (lossless candidates + ≥ 90, up to 12 re-encodes) | Implemented, default |
| High compression (lossless candidates + ≥ 85, up to 13 re-encodes) | Implemented |
| Maximum compression (lossless candidates + ≥ 80, up to 14 re-encodes) | Implemented |
| Web & Sharing (lossless candidates + ≥ 70, up to 14 re-encodes) | Implemented |

Lossy candidates must also pass the regional check: the worst of up to six
representative 256×256 regions must score at least the threshold minus 10.
Tile choice and margin are provisional and not calibrated against human
ratings.

## Metadata preservation (optimized JPEGs)

Everything from the start of the file up to the first frame header is copied
byte for byte: APP0 (JFIF), APP1 (EXIF and XMP), APP2 (ICC), APP13 (IPTC),
APP14 (Adobe), COM and the rest. The new quantization tables, Huffman tables,
frame header and scans follow. The splice is verified after writing: the
metadata prefix must be identical, and the output must parse as a single JPEG
with no trailing data. If verification fails, the result is
`METADATA_INTEGRITY_FAILED` and nothing is written.

The EXIF orientation is not changed, because pixels are not rotated.

**Remove location** is the exception to the byte-for-byte copy, for every
format. The EXIF GPS directory, the coordinate and place fields of XMP and
IPTC, and the `©xyz` and `loci` atoms of a Motion Photo video are removed; the
rest is kept. The source is cleaned in memory before the usual checks, and the
output is read again: one that still names a location is refused. A file whose
metadata cannot be read reliably is skipped, not passed through.

## Known limitations

- The quality metric reads matrix/TRC ICC profiles (sRGB, Display P3, Adobe
  RGB, ProPhoto, Rec. 2020, gray gamma) and scores in linear sRGB
  ([ADR 0011](adr/0011-icc-aware-scoring.md)). Untagged files are treated as
  sRGB. LUT-only, CMYK or malformed profiles, and profiles that do not match
  the image, are skipped with `UNSUPPORTED_COLOR_PROFILE` in the scored
  profiles; **Lossless** still works. Thresholds are calibrated on sRGB
  content only.
- Files that were already written with optimized Huffman tables (or
  progressive) and whose re-encodes cannot pass the threshold more cheaply
  are skipped with `INSUFFICIENT_SAVINGS`. This is the correct outcome.
- Lossless transcoding drops restart markers (DRI/RSTn). The image data is
  unchanged, but the restart interval is not kept.
- In-place replacement is opt-in in the desktop app, MCP and CLI (see
  [ADR 0012](adr/0012-in-place-replacement.md)); it does not carry over
  explicit ACLs or alternate data streams. Deduplication is limited to
  recognizing earlier outputs through the local history.
- **Remove location** does not interpret captions, keywords or a camera
  maker's private notes, which can also name a place.
- A size limit only lowers the quality. It does not resize, and it skips
  files over the limit that cannot be encoded again, such as HDR and motion
  photos.
- Copies named with placeholders are not recognized by their name when a folder is
  scanned again, unlike copies with a plain suffix.
- Optimized macOS icons were decoded by other programs, not opened on a Mac.
- The SVG, ICO, TGA, QOI, Netpbm, multi-page TIFF and AVIF transparency paths
  were tested with files made by the tests and tools, not with files from
  scanners, cameras or a range of drawing programs.
- Transparent AVIF copies were opened with libavif and dav1d, not with browsers
  or the Windows AV1 extension.
- Real-device HDR results cover only the files under
  [Tested devices](#tested-devices). No real Motion Photo has been tested:
  Motion Photo preservation is covered by synthetic files built from the
  published format only. No other device or app is claimed as compatible.

## Reason codes

| Code | Kind |
| --- | --- |
| `FORMAT_DISABLED`, `CODEC_UNAVAILABLE`, `OPTIMIZED_BY_OTHER_TOOL` | Skip |
| `UNSUPPORTED_FORMAT`, `INVALID_CONTAINER`, `UNSUPPORTED_JPEG_VARIANT`, `UNSUPPORTED_HDR_VARIANT`, `UNSUPPORTED_MOTION_PHOTO`, `UNKNOWN_AUXILIARY_DATA`, `UNSUPPORTED_METADATA_LAYOUT`, `UNSUPPORTED_OPERATION`, `HDR_VALIDATION_UNAVAILABLE`, `QUALITY_THRESHOLD_NOT_MET`, `SIZE_LIMIT_NOT_MET` (no acceptable copy fits the requested size), `INSUFFICIENT_SAVINGS`, `RESOURCE_LIMIT`, `LINK_SKIPPED`, `ALREADY_OPTIMIZED` (the source is byte-identical to an output recorded in local history), `UNSUPPORTED_COLOR_PROFILE` (the ICC profile cannot be used for scoring; Lossless still works), `IDENTICAL_OUTPUT_EXISTS` (a file with the output name already holds exactly the same bytes; `output_path` names it), `IMAGE_TOO_SMALL` (a HEIC copy would have a side under 8 pixels, which Windows cannot write) | Skip (status `skipped`, exit code unaffected) |
| `CONVERSION_SAME_FORMAT`, `CONVERSION_ALPHA_UNSUPPORTED` | Conversion skipped because the source already uses the target format or the target encoder cannot preserve its transparency. |
| `DECODE_FAILED`, `ENCODE_FAILED`, `READ_FAILED`, `WRITE_FAILED`, `METADATA_INTEGRITY_FAILED`, `SOURCE_CHANGED`, `CODEC_NOT_RESPONDING`, plus `OUTPUT_COLLISION` and `PATH_NOT_ALLOWED` when the writer refuses a destination | Failure (status `failed`, CLI exit code 1) |
| `CANCELLED` | Cancelled by the user |

Localized messages for every code are in `crates/svelpix-i18n/locales/*/errors.ftl`.
