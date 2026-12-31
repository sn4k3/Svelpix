# 0024. Optimize multi-page TIFF without dropping pages

Status: Accepted

## Context

Scanners and fax software write several pages into one TIFF. Svelpix skipped
those files, and no path may ever keep the first page and drop the rest.

## Decision

Keep the existing single-page parser and route a linked main directory chain to
a separate document parser for same-format optimization. Conversion and resizing
continue to require a single page.

Inventory the whole classic TIFF or BigTIFF before opening a pixel decoder.
Check that directories, values and strips or tiles occupy distinct in-file
ranges and that any gaps contain only zero padding, with one exception. Pillow
appends each page as a whole file and leaves that file's header behind. A gap
may end with such a header when it sits directly ahead of a later page's first
block, has the document's byte order and variant, and points exactly at that
page's directory. It then holds nothing the positions do not already say, and
the rebuilt copy drops it. Allow at most 10,000 pages,
four billion aggregate pixels, 512 MiB of input and bounded directory and
chunk counts. Apply the configured pixel limit to every page and estimate peak
memory from the largest page and the document's bookkeeping and buffers.

Write pages in the original order and byte order, retaining the TIFF variant
and relocating each page's own metadata. Compare the original strip or tile
payloads with verified Deflate or Group 4 candidates one page at a time.
Preserve payloads from unsupported encodings verbatim. Validate the rebuilt
chain again, comparing retained fields and either unchanged payloads or exact
decoded samples for each corresponding page.

Apply metadata and location removal to all pages. Either request refuses JPEG
strips with embedded APP1 or APP13 markers because the metadata cannot be
safely rewritten while keeping the strip verbatim. Page-one preview
uses the existing TIFF viewer for supported compression.

## Consequences

Scanning-related layouts with overlapping data, subdirectories used as images,
old-style JPEG, maker notes, or unknown offsets remain ineligible. Large and
unusual documents can exceed the parser's bounds before decoding. The
optimizer never flattens a document into one image.
