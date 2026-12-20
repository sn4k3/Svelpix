# 0018. Opt-in format conversion through export

Status: Accepted

Users need copies in a chosen format, sometimes with a crop or resize in the
same operation. The existing source-format resize queue and serialized export
settings retain their behavior.

Conversion uses the existing decoders and geometry rules. The target extension
is selected before the runtime's verified no-clobber write. A source already in
the target format is skipped with `CONVERSION_SAME_FORMAT`. Unsupported
auxiliary data, animations, gain maps and Motion Photos are refused.

PNG always uses lossless coding. WebP and JPEG XL support both lossless and
SSIMULACRA2-scored coding. JPEG and AVIF use scored coding. The bundled AVIF
encoder produces a single opaque image. JPEG and AVIF reject non-opaque
input with `CONVERSION_ALPHA_UNSUPPORTED`. Lossless output must decode to
the resized samples at their reference depth. Lossy output must reach the
requested score and reproduce the reference alpha exactly.

All five targets carry ICC, EXIF and XMP in their native metadata structures.
Conversion applies EXIF orientation to the raster and rewrites IFD0
Orientation to 1. EXIF dimension tags can still describe the source. Strip
metadata keeps ICC and removes EXIF and XMP. JPEG and PNG support an export
comment, governed by the existing omit-comment flag. Encoding limits such as
JPEG marker size and WebP sample depth can cause a skip.

Core tests exercise the target encoders, decoded fidelity, metadata and skip
rules. The batch test checks target extensions, collision handling and
original byte identity.
