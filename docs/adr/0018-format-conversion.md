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
auxiliary data, animations and Motion Photos are refused.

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
camera credential that an earlier recompression invalidated, from an
in-memory copy before conversion. That copy is inspected again with every
usual rule, so the option never admits trailing data or any other skip; the
result records the `unknown_metadata_dropped` check. Conversion could not
carry such segments into another format in any case.

PNG always uses lossless coding. WebP and JPEG XL support both lossless and
SSIMULACRA2-scored coding. JPEG and AVIF use scored coding. The bundled AVIF
encoder produces a single opaque image. JPEG and AVIF reject non-opaque
input with `CONVERSION_ALPHA_UNSUPPORTED`. Lossless output must decode to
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

`ExportOptions::background` is an optional 8-bit sRGB triple, defaulting to
absent. For an alpha source, conversion blends resized, unassociated alpha
over the background in linear-light sRGB, using the same transfer curve as
the alpha-aware resize pipeline. It emits RGB without an alpha channel.
Blending retains 16-bit precision before the target's existing depth
constraints. Supported non-sRGB ICC profiles are rendered into sRGB for the
blend, and their source profiles are removed from the copy. Unsupported
profiles still cause a skip. The Convert toggle defaults to off with white
as the remembered colour. CLI and MCP export inputs are unchanged.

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
`CONVERSION_ALPHA_UNSUPPORTED`. GIF carries no ICC, EXIF or XMP: EXIF or XMP
skips with `UNSUPPORTED_METADATA_LAYOUT` unless metadata is stripped, and an
opaque image with a non-sRGB profile is rendered to sRGB.

`auto` is a target choice, not a format. It runs the single-format
conversion for every supported format except the source's (kept when
transparency is replaced) and, with `lossless`, only for lossless-capable
formats, then writes the smallest accepted copy. Each format keeps its own
skip rules, so transparency, metadata and score decide eligibility. The
chosen format is reported on the result (`output_format`, and `format` on the
export), names the output extension, and an `auto_format` check lists every
format's size or skip reason. When none is accepted, the most specific skip
reason is reported.

Core tests exercise the target encoders, decoded fidelity, metadata and skip
rules. The batch test checks target extensions, collision handling and
original byte identity.
