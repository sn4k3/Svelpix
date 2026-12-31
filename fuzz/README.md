# Fuzzing

[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) targets for the parsers
that read untrusted input. This crate is not a workspace member: libFuzzer
needs a nightly toolchain.

| Target | Covers |
| --- | --- |
| `jpeg_inventory` | Marker inventory, container signals (XMP, MPF, ICC, trailing data), quality estimation |
| `exif_orientation` | EXIF/TIFF parsing |
| `gain_map` | UltraHDR / ISO 21496-1 gain maps and MPF |
| `motion_photo` | Motion Photo XMP and trailing video |
| `inspect` | The full inspection every interface runs |
| `describe` | The Inspect report: properties, tables and metadata of every format |
| `bmp` | BMP parser and budgeted decoder |
| `tiff` | Classic TIFF and BigTIFF parsing, metadata and budgeted decoding |
| `drop_unknown` | Drop unrecognised metadata for GIF, WebP and JPEG XL, and GIF XMP reading and writing |
| `avif_alpha` | AVIF container with its alpha item, and both AV1 images when small |
| `svg` | The SVG guard, optimizer, checker and renderer |
| `ico` | ICO directory, PNG and bitmap entries, decoded |
| `icns` | ICNS container, table of contents, PNG entries decoded, location check of copied entries |
| `tga`, `qoi`, `pnm` | The strict checks and decoder of each source format |
| `tiff_pages` | Multi-page TIFF parsing, optimization and equality checks |

```powershell
cargo install cargo-fuzz
cargo +nightly fuzz run jpeg_inventory -- -max_total_time=300
```

Seed a corpus with your own JPEGs in `fuzz/corpus/<target>/` (ignored by Git;
never commit personal photos). A crash reproduces with
`cargo +nightly fuzz run <target> fuzz/artifacts/<target>/<file>`; add the
input as a regression test in the crate that owns the parser.
The `bmp` and `drop_unknown` targets were added after the 2026-12-21 campaign
and have only had a one-minute run each (2026-12-23, no crashes).
