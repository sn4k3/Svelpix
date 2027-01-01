# 0025. Optimize existing macOS icons (ICNS)

Status: Accepted

## Context

[ADR 0023](0023-icns.md) made ICNS a conversion target only. Existing icons are
often larger than they need to be, since their PNG pictures were compressed
quickly. The same file can also hold JPEG 2000 pictures, the old RGB, ARGB,
mask and 1-bit entries, a table of contents, a property list, and whole icons
for the dark and selected variants.

## Decision

- Read every `.icns` file, and rewrite only its PNG entries: those of type
  `icp4`, `icp5`, `icp6`, `ic04`, `ic05`, `ic07` to `ic14`, `icsb`, `icsB`,
  `sb24` and `SB24` whose data is a PNG. Everything else is copied byte for
  byte, in the same order. JPEG 2000 is neither decoded nor re-encoded, so no
  codec is added.
- Recompress a PNG as for ICO ([0022](0022-ico.md)): reductions disabled, so
  colour type and depth stay, and the same chunks in the same order, except
  Apple's `iDOT`, which maps where the old image data was split. Use the
  result only when it is smaller, or when metadata has to be removed. Every
  rewritten picture is decoded and compared, sample for sample.
- A table of contents has to come first and list the type of every entry after
  it. Its lengths are written from the entries of the copy. None is added.
- The result is a fixed point: a second run finds nothing smaller and reports
  `INSUFFICIENT_SAVINGS`, like other formats.
- Refuse lengths that do not add up to the file (`INVALID_CONTAINER`), data
  after the declared length (`UNKNOWN_AUXILIARY_DATA`), a table of contents
  that does not match (`UNSUPPORTED_METADATA_LAYOUT`), and PNG entries that are
  damaged, animated, HDR or hold chunks that are unsafe to copy. Limit files to
  32 MiB and 256 entries, PNG pictures to 1024 pixels a side and 8 Mi pixels in
  total.
- **Remove location** edits PNG entries. An entry that is only copied cannot be
  edited, so a location in a JPEG 2000 picture or in a variant, or metadata
  there that cannot be checked, skips the icon (`UNSUPPORTED_METADATA_LAYOUT`).
  JPEG 2000 files are checked box by box without decoding them.
- **Remove metadata** acts on PNG entries only. Copied entries keep theirs.
- The preview is the largest PNG picture. An icon with only other pictures is
  inspected and optimized, and its preview says that nothing can be shown.
- An `.icns` source is not converted or resized
  (`MULTIPLE_IMAGES_UNSUPPORTED`), as with ICO.
- ICNS has a format switch, on by default, and watched folders treat it like
  ICO and SVG: they warn when originals would be rewritten without a backup.

## A signed application bundle

macOS records a hash of every file in a signed `.app` bundle. Replacing the icon
inside one with a smaller file breaks the signature, even though the picture is
identical: macOS can refuse to open the app. Optimize the icon in the project
that builds the app, before it is signed, not inside the installed app. The
application does not warn about this.

## Consequences

Savings come from PNG entries only. Icons made of JPEG 2000 or old-format
pictures stay as they are. Pictures inside dark and selected variants are not
recompressed. The cap of 32 MiB matches ICO.

## Verification

The tests build and read the containers with their own code. Outputs for real
icons from open-source projects were also decoded with Pillow. No Mac was
available: the copies have not been seen in Finder, the Dock or an app bundle.
