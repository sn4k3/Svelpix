# Architecture decision records

| ADR | Title | Status |
| --- | --- | --- |
| [0001](0001-workspace-architecture.md) | Workspace layout: one engine, thin interfaces | Accepted |
| [0002](0002-gpui-distribution.md) | GPUI distribution: gpui-kit 1.1.0, pinned | Accepted |
| [0003](0003-gate-a-jpeg-codecs.md) | Gate A JPEG codecs and quality metric | Accepted (Gate B revisits) |
| [0004](0004-static-msvc-crt.md) | Static MSVC C runtime on Windows | Accepted |
| [0005](0005-localization-fluent.md) | Localization with Project Fluent | Accepted |
| [0006](0006-mcp-rmcp-stdio.md) | MCP server: official Rust SDK, stdio only, deny by default | Accepted |
| [0007](0007-output-safety.md) | Separate output folder and verified no-clobber writes | Partly superseded (writer rules apply; [0012](0012-in-place-replacement.md)) |
| [0008](0008-lossless-transcode.md) | Lossless JPEG transcoding as a verified candidate | Accepted |
| [0009](0009-mcp-jobs.md) | MCP optimization jobs | Accepted |
| [0010](0010-local-history.md) | Local history in SQLite | Accepted |
| [0011](0011-icc-aware-scoring.md) | ICC-aware quality scoring | Accepted |
| [0012](0012-in-place-replacement.md) | Transactional in-place replacement (CLI, opt-in) | Accepted |
| [0013](0013-streamed-metric.md) | Streamed, bit-identical SSIMULACRA2 | Accepted |
| [0014](0014-jpegli-evaluation.md) | Jpegli evaluated, not adopted yet | Accepted |
| [0015](0015-motion-photos.md) | Motion Photo 1.0 with byte-exact video | Accepted |
| [0016](0016-ultra-hdr-gain-maps.md) | Ultra HDR gain maps kept byte-exact, HDR rendition checked | Accepted |
| [0017](0017-system-codecs-unsafe-exception.md) | System codecs and their unsafe exception | Accepted |
| [0018](0018-format-conversion.md) | Opt-in format conversion through export | Accepted |
| [0019](0019-explorer-context-menu.md) | File Explorer menu as a small context-menu handler | Accepted |
| [0020](0020-avif-alpha.md) | AVIF transparency as an exact second image | Accepted |
| [0021](0021-svg.md) | SVG: a guard before the renderer, an optimizer on the original text | Accepted |
| [0022](0022-ico.md) | Optimize ICO and create Windows icons | Accepted |
| [0023](0023-icns.md) | Create macOS icons (ICNS) | Accepted |
| [0024](0024-multipage-tiff.md) | Optimize multi-page TIFF without dropping pages | Accepted |
| [0025](0025-icns-optimize.md) | Optimize existing macOS icons (ICNS) | Accepted |
| [0026](0026-taskbar-button.md) | Progress and buttons on the Windows taskbar | Accepted |

Template: context, decision, consequences, and the evidence or verification
that supports the decision. Supersede an ADR with a new one instead of
rewriting it.
