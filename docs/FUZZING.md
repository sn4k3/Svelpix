# Fuzzing

Status: **short libFuzzer runs of the targets below; one finding, fixed.** This records
what was run and what it found. It is not a claim that the parsers are free of
defects. Targets and their purpose are listed in
[fuzz/README.md](../fuzz/README.md).

## Campaign 2026-12-31: ICNS reading

The branch that adds ICNS optimization, in a `rust:1.100.1-trixie` container on
Docker Desktop with `rustc 1.103.0-nightly (528ecff3e 2026-12-30)`, the same
limits as below (`-rss_limit_mb=2048 -timeout=30 -max_len=65536`), one worker
each, at the same time. Seeds were small generated icons and one real icon. No
crash, timeout or out-of-memory.

| Target | Seconds | Executions | Cov (edges) | Ft (features) | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| `icns` | 1500 | 12,925,507 | 1,838 | 7,087 | 536 MB |
| `inspect` | 600 | 13,685,864 | 5,115 | 11,995 | 509 MB |
| `describe` | 600 | 3,897,369 | 5,472 | 13,096 | 537 MB |

## Campaign 2026-12-31: added formats

A copy of the branch that adds SVG, ICO, TGA, QOI, Netpbm, AVIF transparency
and multi-page TIFF, in a `rust:1.100.1-trixie` container on Docker Desktop
(kernel `6.18.58.1-microsoft-standard-WSL2`), with `rustc 1.103.0-nightly
(528ecff3e 2026-12-30)`, `cargo-fuzz 0.13.2`, gcc 14.2.0 and clang 19.1.7,
AddressSanitizer and debug assertions on. The `rust:1.100.1-bookworm` image
does not work on this kernel: the AddressSanitizer of its compilers loops
during the native builds.

The seven targets ran at the same time, one worker each, with
`-rss_limit_mb=2048 -timeout=30 -max_len=65536`: 600 seconds for `svg`, `ico`,
`avif_alpha` and `tiff_pages` and 300 seconds for `tga`, `qoi` and `pnm`, from
small generated seeds.

| Target | Executions | Cov (edges) | Ft (features) | Peak RSS |
| --- | ---: | ---: | ---: | ---: |
| `svg` (run again after the fix) | 280,214 | 22,199 | 79,832 | 576 MB |
| `ico` | 20,280,169 | 1,178 | 1,783 | 516 MB |
| `avif_alpha` | 2,140,977 | 25,082 | 81,857 | 492 MB |
| `tiff_pages` | 1,337,763 | 4,180 | 17,040 | 362 MB |
| `tga` | 12,248,675 | 490 | 782 | 495 MB |
| `qoi` | 9,904,701 | 304 | 859 | 474 MB |
| `pnm` | 14,094,015 | 927 | 2,381 | 502 MB |

**Finding.** After about 524,000 inputs `svg` panicked on an integer overflow
while Svelpix estimated what drawing a filtered group would cost: a shape with
an enormous coordinate. A release build would have wrapped and underestimated
the cost. The arithmetic now saturates
(`an_enormous_shape_in_a_layer_does_not_overflow` in
`svelpix-core/tests/svg.rs`), the crashing input passes, and the second `svg`
run found nothing. No other crash, timeout or out-of-memory. These runs are
short, and the C libraries behind some codecs have no coverage instrumentation.

### After the review fixes, same day

The readers changed after a review ran again, in the same image and with the
same limits and nightly (`cargo-fuzz 0.13.2`), 600 seconds each, from small
generated seeds. `tiff_pages` and `describe` ran last, on the final code. No
crash, timeout or out-of-memory.

| Target | Executions | Cov (edges) | Ft (features) | Peak RSS |
| --- | ---: | ---: | ---: | ---: |
| `ico` | 51,317,870 | 1,287 | 2,550 | 600 MB |
| `tiff` | 16,670,396 | 3,196 | 12,236 | 435 MB |
| `svg` | 2,227,831 | 11,828 | 52,788 | 457 MB |
| `qoi` | 29,672,175 | 341 | 905 | 541 MB |
| `tiff_pages` | 1,624,604 | 4,684 | 20,298 | 384 MB |
| `describe` | 3,316,209 | 9,766 | 28,217 | 524 MB |

## Campaign 2026-12-21

| Item | Value |
| --- | --- |
| Commit | `11fb51a2f270d0f580a5f227e70a009752f1340a` (`main`, fresh `git clone`, no local changes) |
| Host | WSL 2, distro WLinux (Pengwin 26.02.5, Debian 13), kernel `6.18.58.1-microsoft-standard-WSL2`, 32 logical CPUs, 56 GB RAM |
| Toolchain | `rustc 1.103.0-nightly (47a8f579a 2026-12-20)`, `cargo-fuzz 0.13.2`, `libfuzzer-sys 0.4.13`, `cc (Debian 14.2.0-19)` |
| Native build tools | CMake 3.31.6, NASM 2.16.03, libclang 18.1.1 (`LIBCLANG_PATH`), all installed in user space (no root) |
| Sanitizer | AddressSanitizer (`cargo fuzz` default), debug assertions on, `--release` |
| Concurrency | At most 4 workers at a time: the four small targets in parallel (1 worker each), then `inspect` with `-fork=4` |

Command per target (`<n>` is 1, or `-fork=4` for `inspect`):

```sh
cargo +nightly fuzz run <target> -- -max_total_time=900 -rss_limit_mb=2048 \
  -max_len=65536 -timeout=30 -print_final_stats=1 [-fork=4]
```

### Results

| Target | Executions | Exec/s | Cov (edges) | Ft (features) | Corpus | Peak RSS | Crashes / timeouts / OOMs |
| --- | ---: | ---: | ---: | ---: | --- | ---: | --- |
| `exif_orientation` | 199,381,632 | 221,289 | 93 | 179 | 70 files, 16,304 B | 774 MB | 0 / 0 / 0 |
| `jpeg_inventory` | 12,288,144 | 13,638 | 945 | 3,453 | 783 files, 2,169 KB | 573 MB | 0 / 0 / 0 |
| `gain_map` | 24,056,283 | 26,699 | 618 | 2,238 | 810 files, 1,113 KB | 567 MB | 0 / 0 / 0 |
| `motion_photo` | 18,402,403 | 20,424 | 891 | 3,204 | 951 files, 1,225 KB | 602 MB | 0 / 0 / 0 |
| `inspect` (4 workers) | 101,731,133 | about 111,000 (total) | 4,642 | 11,372 | 2,405 files | not reported in fork mode | 0 / 0 / 0 |

Notes on the numbers:

- Wall time was 901 s per single-worker target and 915 s for `inspect`.
- Cov, ft and corpus come from the final libFuzzer status line. Corpus counts
  are libFuzzer's in-memory corpus after minimization, not the files on disk.
- `inspect` ran in fork mode, which prints no final stats block. Its exec/s is
  total executions divided by wall time.
- `exif_orientation` stopped finding new coverage within the first minute (it
  parses one small structure); its figures are saturated.

### Findings

None. No crash, timeout (30 s) or out-of-memory (2 GB RSS limit) in any target.
`fuzz/artifacts/` is empty.

### Seeds

Seeds are not in the repository (the repo ships no binary fixtures). The same 20
files were copied into each target's corpus:

- Synthetic: minimal 8x8 JPEGs with JFIF, EXIF (little endian orientation),
  split ICC, XMP gain map (`hdrgm:*`), XMP Motion Photo plus a trailing MP4
  `ftyp`, trailing data, and an MPF primary plus secondary image; bare TIFF
  EXIF headers (big and little endian) for `exif_orientation`; tiny PNG, GIF,
  TIFF, WebP (VP8L header only), and AVIF, HEIC and JXL signature stubs.
- Project media: the first 16 KB of `desktop-08-compare-quality1.jpg`
  and `desktop-08-compare-quality2.jpg` in `media/screenshots/`, and
  `media/svelpix-app-icon.png` and `svelpix-dark-theme.png`.

### Limits of this run

- C libraries linked by the codecs (libjxl, libwebp, libjpeg-turbo,
  libdeflate) are built with `-fsanitize=address` but without coverage
  instrumentation. Coverage guidance applies to the Rust code only; memory
  errors in C code are still caught by AddressSanitizer.
- AVIF, HEIC and JXL seeds are signature stubs, not real files, so the deep
  decoders for those formats were barely reached by `inspect`.
- libheif is loaded at run time and is not installed in the distro, so the
  Linux system codec path was not exercised.
- Inputs were capped at 64 KB (`-max_len=65536`).
- Windows (MSVC) and macOS were not fuzzed.
- 15 minutes is a short run. Coverage was still growing slowly at the end for
  `inspect` (cov 4,612 at 713 s, 4,642 at 915 s).

## Reproduce

Prerequisites in addition to those in `fuzz/README.md`: a nightly toolchain,
`cargo install cargo-fuzz`, a C/C++ compiler, CMake, NASM and libclang
(`LIBCLANG_PATH` pointing to the directory holding `libclang.so`; the
`jxl-codec-sys` build script uses bindgen). Build in a clone on the Linux
filesystem, not under `/mnt/<drive>`.

```sh
git clone <repo> ~/svelpix-fuzz && cd ~/svelpix-fuzz
git checkout 11fb51a2f270d0f580a5f227e70a009752f1340a
mkdir -p fuzz/corpus/inspect          # add seeds here
cargo +nightly fuzz run inspect -- -max_total_time=900 -rss_limit_mb=2048 \
  -max_len=65536 -timeout=30 -print_final_stats=1 -fork=4
```

A crash is saved under `fuzz/artifacts/<target>/`. Reproduce it with
`cargo +nightly fuzz run <target> fuzz/artifacts/<target>/<file>`, minimize it
with `cargo +nightly fuzz tmin <target> <file>`, and add it as a regression test
in the crate that owns the parser.

The `bmp` target exercises the shared BMP parser and budgeted decoder. It was added after the 2026-12-21 campaign. A one-minute run without seeds on 2026-12-23 (13.2 million inputs) found no crashes.

The `drop_unknown` target exercises what **Drop unrecognised metadata**
removes from GIF, WebP and JPEG XL files, and the GIF XMP reader and writer.
Beyond not crashing, it checks that each stripper only shrinks the file,
reports what it removed, leaves nothing more to remove, and hands its result
to the usual parser. Good seeds are small GIF, WebP and JPEG XL container
files with extra application extensions, chunks or boxes. It was added after
the 2026-12-21 campaign. A one-minute run without seeds on 2026-12-23 (16.4
million inputs) found no crashes.

The `tiff` target covers classic TIFF and BigTIFF parsing, including both
classic byte orders, conversion-output parsing, metadata queries and
conversion metadata, plus budgeted decoding and sample extraction. It was added
after the 2026-12-21 campaign. On 2026-12-27, on the same host and toolchain and
from the uncommitted working tree, eight parallel workers sharing one corpus ran
for 120 seconds each (`-jobs=8 -workers=8 -max_total_time=120`, other limits as
above): 13,691,063 executions, 3,471 edges, about 12,800 features and a peak of
427 MB per worker. No crash, timeout or out-of-memory. The 96 seeds were
generated 8x8 images: classic TIFF and BigTIFF, both byte orders, 1, 3 and 4
channels, 8 and 16 bits, uncompressed and Deflate, with and without metadata.
The run was short.

When libclang comes without its own headers, bindgen fails with `'stddef.h' file
not found`; set `BINDGEN_EXTRA_CLANG_ARGS="-I$(gcc -print-file-name=include)"`.
