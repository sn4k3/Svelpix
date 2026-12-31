# 0018. Opt-in format conversion through export

Status: Accepted

Users need copies in a chosen format, sometimes with a crop or resize in the
same operation. The existing source-format resize queue and serialized export
settings retain their behavior.

Conversion uses the existing decoders and geometry rules. The target extension
is selected before the runtime's verified no-clobber write. A source already in
the target format is skipped with `CONVERSION_SAME_FORMAT` unless replacing
its alpha channel with a background colour. By default the
desktop Convert page changes the extension beside the source. It can also
append a user-defined suffix or write to another folder. Unsupported
auxiliary data and Motion Photos are refused. Animation conversion is
limited to GIF, WebP and APNG (below).

HDR is refused by default. Conversion honors `OptimizationPolicy::discard_hdr`
using the same verified JPEG gain-map removal and Apple HEIF SDR base paths
as optimization. The source inspection still reports HDR and the exported
copy records the `hdr_discarded` validation check. PQ, HLG and other HDR
variants without an established SDR path keep their existing skip reasons.
A JPEG whose gain-map metadata survives but whose gain map another tool
already removed (nothing follows the primary image) is SDR in fact: with
`discard_hdr` the stale MPF, ISO 21496-1 and structural XMP are dropped,
for optimization too; without it the file still skips.

`ExportOptions::drop_unknown_metadata` (off by default, desktop only for now)
removes unrecognized JPEG APP segments, such as private camera records or a
camera credential that an earlier recompression invalidated, and GIF
application extensions other than loop (`NETSCAPE…`, `ANIMEXTS…`) and XMP
extensions, top-level WebP chunks and JPEG XL container boxes (plain or
`brob`) of unknown kind, from an in-memory copy before conversion. Loop
extensions are never removed, because that would change how often the
animation plays. AVIF and HEIF are not covered: their item locations are
file offsets and unknown properties may be essential, so removing a box
safely would mean rewriting the item tables. Unknown top-level boxes after
the image data are not removed either: that is where ISO BMFF files keep
appended data, such as the video of a Samsung Motion Photo (`mpvd`), so
they count as data after the image and still skip.
That copy is inspected again with every
usual rule, so the option never admits trailing data or any other skip; the
result records the `unknown_metadata_dropped` check. Conversion could not
carry such segments into another format in any case.

PNG, TIFF, BMP, ICO and ICNS always use lossless coding. WebP and JPEG XL support both lossless and
SSIMULACRA2-scored coding. JPEG and AVIF use scored coding. JPEG rejects
non-opaque input with `CONVERSION_ALPHA_UNSUPPORTED`. AVIF keeps transparency
in a second, lossless image ([ADR 0020](0020-avif-alpha.md)) and rejects only
alpha that is not made of exact 8-bit values. Lossless output must decode to
the resized samples at their reference depth. Lossy output must reach the
requested score and reproduce the reference alpha exactly. HEIC uses the
system codec with the same quality search. Both system encoding and decoding
must be available. HEIC takes opaque RGB at 8 bits per channel, so 16-bit
input is rounded to 8 bits and sources carrying alpha are skipped with
`CONVERSION_ALPHA_UNSUPPORTED` when no background is supplied.

Conversion is not optimization: by default a copy may be larger than its
source. Two opt-in `ExportOptions` flags, desktop only for now, change that.
`always_convert` keeps the highest-quality encode when even it misses the
score target, which happens with formats such as lossy WebP whose 4:2:0
chroma caps the score of detailed photos. The result reports the score it
reached and a not-applicable `perceptual_fidelity` check naming the target.
Transparency, metadata and every other rule still skip. `require_smaller`
skips a copy that is not smaller than the original with
`INSUFFICIENT_SAVINGS`. The Convert page's "Only keep smaller files" toggle,
off by default, selects `require_smaller`; with it off the page sets
`always_convert`.

The Convert page chooses from the queue's profiles, custom ones included,
with its own selection. The profile's score becomes `min_score`. A custom
profile also travels as `ExportOptions::custom` (skipped by serde, so not
part of the CLI or MCP schema): its fixed quality or adaptive range narrows
the format's quality search (the nearest end when they do not overlap), and
its sampling, tables and progressive coding set the JPEG encoder. Its
`format_qualities` replace the quality for single formats, because every
encoder has its own quality scale. Without a custom profile, JPEG copies use
Robidoux tables. Every resized or converted JPEG is repacked losslessly
([ADR 0008](0008-lossless-transcode.md)) as baseline and progressive, or only
as the custom profile says, and the smallest file is kept. Conversion first finds the lowest
quality at full colour resolution (4:4:4), then searches 4:2:0 from that
quality upwards and keeps the smaller copy that meets the score. Photos whose
colour detail does not survive 4:2:0 cost one extra trial. The Lossless
profile selects `lossless` where the target supports it
and Maximum Quality otherwise.

`ExportOptions::background` is an optional 8-bit sRGB triple, defaulting to
absent. For an alpha source, conversion blends resized, unassociated alpha
over the background in linear-light sRGB, using the same transfer curve as
the alpha-aware resize pipeline. It emits RGB without an alpha channel.
Blending retains 16-bit precision before the target's existing depth
constraints. Supported non-sRGB ICC profiles are rendered into sRGB for the
blend, and their source profiles are removed from the copy. Unsupported
profiles still cause a skip. The Convert toggle defaults to off with white
as the remembered colour. CLI and MCP export inputs are unchanged.

Colour AVIF copies are coded as 10-bit full-range BT.601 YCbCr at full colour
resolution (AV1 High profile, as the 8-bit RGB planes used before were).
Grayscale copies stay 8-bit, except transparent ones, which are 10-bit like
their alpha image.

SVG sources are rendered at the size the export rules ask for instead of being
resampled, so they alone may be copied larger than their own size
([ADR 0021](0021-svg.md)). TGA, QOI and Netpbm are sources only.

ICO is a target that holds several sizes of one picture, each no larger than
the source ([ADR 0022](0022-ico.md)). It is not tried by `auto` or compared
with other formats, and an ICO source is not converted
(`MULTIPLE_IMAGES_UNSUPPORTED`). ICNS is the same kind of target for macOS,
and is never a source either ([ADR 0023](0023-icns.md),
[0025](0025-icns-optimize.md)). Multi-page TIFF sources are refused, so no
page is dropped ([ADR 0024](0024-multipage-tiff.md)).

Targets carry ICC, EXIF and XMP in their native metadata structures. For
HEIC, the ICC profile is a primary image property and EXIF/XMP are metadata
items linked to that image. A grayscale ICC profile is incompatible with the
RGB HEIC path. Metadata that cannot be carried causes a skip with a reason
and the affected fields.
Conversion applies EXIF orientation to the raster and rewrites IFD0
Orientation to 1. EXIF dimension tags can still describe the source. Strip
metadata keeps ICC and removes EXIF and XMP. JPEG, PNG and GIF support an
export comment with the source and target formats and the output size (for
example `Exported by Svelpix 1.0.0 | format=png-jpeg size=1142x887`), governed
by the existing omit-comment flag. Encoding limits such as
JPEG marker size and WebP sample depth can cause a skip.

GIF is a target with no quality setting: one 256-colour palette encoding,
accepted as exact when it decodes to the resized pixels and otherwise only
when it reaches the score. It keeps on-or-off transparency (soft edges from
resizing round at one half), so partly transparent sources skip with
`CONVERSION_ALPHA_UNSUPPORTED`. GIF carries XMP (an `XMP DataXMP`
application extension after any loop extension) but no ICC or EXIF: EXIF
skips with `UNSUPPORTED_METADATA_LAYOUT` unless metadata is stripped, and an
opaque image with a non-sRGB profile is rendered to sRGB.

TIFF writes a little-endian classic TIFF (`.tif`) with 8- or 16-bit grayscale
or RGB samples and optional unassociated alpha. It compares Deflate strips
with and without horizontal prediction and keeps the smaller encoding.
The writer stores ICC and XMP in IFD0, relocates the EXIF, GPS and
interoperability directories, and sets Orientation to 1. It drops image
structure tags specific to the source raster and reports a dropped EXIF
thumbnail in validation. TIFF copies omit the export comment.

BMP writes bottom-up rows padded to four-byte boundaries. Opaque output
uses 24-bit BI_RGB with BITMAPINFOHEADER. Transparent output uses 32-bit
BI_BITFIELDS with BITMAPV5HEADER and an unassociated alpha mask. Grayscale
expands to RGB, and 16-bit samples round to eight bits per channel. Verification
decodes the written subset and compares the rounded samples, including alpha.
EXIF or XMP requires metadata stripping to avoid `UNSUPPORTED_METADATA_LAYOUT`
and EXIF orientation is applied to the raster. An ICC profile also selects
BITMAPV5HEADER for opaque output. V5 marks sRGB as LCS_sRGB and stores
non-sRGB ICC profiles after the pixel array as PROFILE_EMBEDDED with an
offset relative to the DIB header. BMP copies omit the export comment.
BMP is a conversion source and target. The reader accepts Windows BMP files
with CORE, INFO, V2, V3, V4 and V5 headers, indexed palettes (including RLE4
and RLE8), RGB and bitfields, and embedded V5 ICC profiles. It normalizes
rows to top-down order and expands packed channels to eight bits using
nearest rounding. Writer verification uses the same reader. BMP carries no
EXIF or XMP. Optimization skips BMP with `UNSUPPORTED_FORMAT`.

The parser adds an untrusted-input surface. It bounds header, palette, pixel,
RLE and ICC ranges, caps dimensions and decoded memory, and rejects linked
profiles, unsupported compression and unknown trailing data.

JPEG-to-PNG and JPEG-to-WebP conversion embed the EXIF payload with its
directory offsets intact and update orientation in place. TIFF merges the
source IFD0 into the new raster's directory and relocates its metadata.
MakerNote bytes are preserved as an opaque blob. Absolute offsets inside
that blob may break after relocation, as with other tools that rewrite EXIF.

`auto` runs single-format conversion for the supported targets, excluding
TIFF, BMP, ICO, ICNS and the source format (eligible when transparency is replaced).
With `lossless`, it tries only lossless-capable
formats, then writes the smallest accepted copy. Each format keeps its own
skip rules, so transparency, metadata and score decide eligibility. The
chosen format is reported on the result (`output_format`, and `format` on the
export), names the output extension, and an `auto_format` check lists every
format's size or skip reason. When none is accepted, the most specific skip
reason is reported. For a lossy-coded source (JPEG, HEIC, AVIF, lossy WebP,
XYB JPEG XL) outside lossless mode, PNG and GIF run last and only when no
other format gave a copy, since an exact or palette copy keeps the source's
coding noise at full cost; `auto_format` lists them as not tried. Animated
sources try GIF, WebP and APNG, omitting the input format.

### Animated GIF to animated WebP

An animated GIF converts to WebP at its own size. The GIF is composed into whole RGBA canvases as browsers show them:
transparent pixels keep what is below, the background colour is ignored
(cleared areas become transparent) and each disposal applies before the next
frame. Every index stream is first checked, end code included, by the frame
decoder the GIF optimizer uses. Canvases stream into libwebp's animation
encoder one at a time ([ADR 0017](0017-system-codecs-unsafe-exception.md));
GIF delays become the same milliseconds, and a GIF loop count of n becomes n + 1
plays (no loop extension plays once, 0 plays forever), matching browsers.

The copy is decoded by `image-webp`, independent of the libwebp that wrote it,
and both animations are walked along the time browsers show them (frames of
10 ms or less last 100 ms), so frames merged by the encoder still compare.
Size, play count and total time must match. The Lossless profile requires
every shown canvas to match; other profiles also binary-search a lossy
quality, scored by the lowest per-canvas SSIMULACRA2 with exact alpha, and
keep the smaller of the two copies. Above 150 million pixels across all
frames only the lossless copy is tried; above a billion the file is skipped
with `RESOURCE_LIMIT`. WebP carries GIF XMP when metadata stripping is off.

The reverse, animated WebP to animated GIF, reads the WebP with `image-webp`
after refusing unknown chunks and trailing data. Each frame gets its own
palette from the gif crate (exact up to 256 colours, NeuQuant beyond), so a
copy is exact or scored by its lowest frame SSIMULACRA2; the Lossless profile
accepts only an exact copy, which is why Auto tries GIF for animations even
then. Partial transparency needs a background colour. Durations go to the
nearest 10 ms (kept above 10 ms when the source is, so browsers do not show
100 ms) and the check is made against those rounded durations, reported in
`animation_timing`. Frames store only the changed rectangle; when some pixel
turns transparent between frames, every frame is a whole canvas restored to
the background. The copy is reparsed and composed with the same GIF code used
for sources, and it gets the export comment unless comments are omitted.
GIF carries XMP. EXIF requires metadata stripping, and non-sRGB profiles
cause a skip.

Core tests exercise the target encoders, decoded fidelity, metadata and skip
rules. The batch test checks target extensions, collision handling and
original byte identity.

### Animated PNG

GIF, WebP and APNG share the animation conversion path. APNG decoding
streams one frame at a time and applies the frame's blend and disposal.
The visible canvas is composited at 16 bits for 16-bit sources. Lossless
conversion requires a reversible 8-bit reduction. Scored conversion uses
the full-depth reference and checks alpha exactly.

APNG delays use rational seconds. WebP and GIF copies use the difference
between consecutive rounded cumulative times. A delay remains on the
same side of the 10 ms browser threshold. The check walks the source with
the intended rounded durations. An unrepresentable play count or hidden
default image causes a skip.

APNG output is exact and 8-bit. The writer merges equal adjacent canvases
only when shown time stays the same. It compresses the changed rectangle
with oxipng and uses source or over blending. It uses a shared palette for
up to 256 RGBA colours, and RGB or RGBA beyond that. The first frame fills
the canvas and uses IDAT. The copy is reparsed, decoded and checked for
pixels, timing, plays and metadata. It carries supported ICC, EXIF and XMP
under the static PNG rules.

Auto tries the other animation formats and keeps the smallest passing copy.
It defers APNG for WebP sources with lossy frames until GIF has failed.
