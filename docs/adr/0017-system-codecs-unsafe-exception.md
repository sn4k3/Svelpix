# ADR 0017 — System codecs and their unsafe exception

## Decision

HEIC optimization uses the HEIF and HEVC codecs installed on the system. The
application does not ship an HEVC codec.

- **Windows:** Windows Imaging Component (WIC) with Microsoft's HEIF Image
  Extensions and HEVC Video Extensions.
- **macOS:** ImageIO and CoreGraphics, which are part of the operating system.
- **Linux and other Unix systems:** the installed `libheif`, loaded at run time
  with `libloading`, and its HEVC plugins (libde265 to decode, x265 to
  encode). Nothing is linked at build time, so a missing library or plugin is
  a run-time skip, not a build or start-up failure.

The workspace denies unsafe Rust. The three backend modules of
`svelpix-syscodec` (`wic`, `imageio`, `libheif`) are the only exception, each
compiled only on its platform. Every unsafe block documents the requirements
for its calls. The public API exposes byte buffers, RGB pixels with
dimensions, an optional colour-signalling request and errors. It exposes no
COM handles, Core Foundation objects, libheif pointers or filesystem
operations.

Shared rules for the backends:

- Buffers are bounded: decoded pixel counts are checked against the caller's
  limit before allocation, and allocation failures are errors, not aborts.
- Every native object has exactly one owner that releases it, and borrowed
  pointers (planes, data) are copied out before their owner is released.
- Errors from the system codec reach the caller as text.
- A cached round-trip probe checks that both encoding and decoding work
  before any file is processed.

Windows specifics: COM initialization is balanced on the calling thread,
including when `CoInitializeEx` returns `S_FALSE`. A thread with an existing
incompatible apartment uses that apartment without uninitializing it.
Interface values release their references before the apartment guard drops.

A Windows decode and encode have a time limit. When memory runs out, Microsoft's
HEVC decoder can lose one of its threads (a stack overflow it swallows), and
`CopyPixels` then waits forever at no CPU use. Nothing can end that call from
outside, so each decode runs on a thread of its own, and the caller stops
waiting after two minutes without progress, plus five seconds for every
megapixel, or on Cancel. The picture is read in strips of 256 rows: Windows
reports no progress events, but it decodes as rows are asked for, so each strip
counts as progress. The pixels are the same as from one read.

The encoder needs the limit too: in a memory-limited run, after a decode had
been given up on, the HEIF encoder waited forever on a lock while creating its
Direct3D device. It reports no progress (the work happens at `Commit`), so its
limit is on the whole call: five minutes, plus fifteen seconds for every
megapixel. A hardware encoder here needs 7 seconds for 108 megapixels; the
margin is for software encoding and paging.

The abandoned thread is not killed. It owns its copy of the input, its COM
objects and its buffers, and releases them itself if the call ever returns;
otherwise they stay until the program ends. After four such threads no further
decode or encode is started, so what is held is bounded by those four plus the
calls already running. libheif on Linux has no limit, since a stack overflow
ends a Linux process instead of one thread; ImageIO on macOS was not examined.

macOS specifics: decoding draws into an 8-bit RGB bitmap in the image's own
colour space, so no colour conversion is applied.

One more module may use unsafe code: `svelpix-codecs`'s
`lossless::animation::libwebp`, which calls libwebp's animation encoder
(`WebPAnimEncoder`) through `libwebp-sys`, the same bundled libwebp the
`webp` crate builds. The `webp` crate's own wrapper holds every frame at
once, cannot be cancelled and ends the animation at timestamp 0, which libwebp
rejects, giving the last frame an averaged duration. The module exposes only
RGBA canvases, durations and bytes; the encoder and each picture have one
owner that frees them, libwebp's output is copied before it is freed, and its
errors reach the caller as text. Its output is checked by a separate
pure-Rust decoder (`image-webp`), never by libwebp itself.

`svelpix-codecs`'s `metric::kernels` also has one unsafe call. The metric's
loops are safe Rust compiled twice on x86-64, the second time with AVX2 and
FMA enabled; calling that copy is unsafe only because the CPU must support
both, which is checked at run time immediately before
([ADR 0013](0013-streamed-metric.md)).

Linux specifics: `heif_init` is called once when present (libheif 1.13 and
later) and never paired with `heif_deinit`, so plugins stay loaded. Callback
code that libheif calls never panics.

## Consequences

The safe codec layer owns the HEIF parser, resource checks and container
rewrites. The runtime still owns verified writes. Each encoder's output must
match the source's HEVC sample format and colour signalling, otherwise the
file is skipped. The Linux backend can request the source's signalling;
WIC and ImageIO choose their own.

Machines without the system codecs, including CI runners, report a skip for
tests that need real HEIC encoding. Set `SVELPIX_REQUIRE_HEIC=1` to treat
codec unavailability as a test failure on a machine configured for HEIC.
