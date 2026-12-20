# 0018. Opt-in format conversion through export

Status: Accepted

Users need copies in a chosen format, sometimes with a crop or resize in the
same operation. The existing source-format resize queue and serialized export
settings retain their behavior.

Conversion uses the existing decoders and geometry rules. The target extension
is selected before the runtime's verified no-clobber write. A source already in
the target format is skipped with `CONVERSION_SAME_FORMAT`. By default the
desktop Convert page changes the extension beside the source. It can also
append a user-defined suffix or write to another folder. Unsupported
auxiliary data, animations, gain maps and Motion Photos are refused.

PNG always uses lossless coding. WebP and JPEG XL support both lossless and
SSIMULACRA2-scored coding. JPEG and AVIF use scored coding. The bundled AVIF
encoder produces a single opaque image. JPEG and AVIF reject non-opaque
input with `CONVERSION_ALPHA_UNSUPPORTED`. Lossless output must decode to
the resized samples at their reference depth. Lossy output must reach the
requested score and reproduce the reference alpha exactly. HEIC uses the
system codec with the same quality search. Both system encoding and decoding
must be available. HEIC takes opaque RGB at 8 bits per channel, so 16-bit
input is rounded to 8 bits and sources carrying alpha are skipped with
`CONVERSION_ALPHA_UNSUPPORTED`.

Targets carry ICC, EXIF and XMP in their native metadata structures. For
HEIC, the ICC profile is a primary image property and EXIF/XMP are metadata
items linked to that image. A grayscale ICC profile is incompatible with the
RGB HEIC path. Metadata that cannot be carried causes a skip with a reason
and the affected fields.
Conversion applies EXIF orientation to the raster and rewrites IFD0
Orientation to 1. EXIF dimension tags can still describe the source. Strip
metadata keeps ICC and removes EXIF and XMP. JPEG and PNG support an export
comment, governed by the existing omit-comment flag. Encoding limits such as
JPEG marker size and WebP sample depth can cause a skip.

Core tests exercise the target encoders, decoded fidelity, metadata and skip
rules. The batch test checks target extensions, collision handling and
original byte identity.
