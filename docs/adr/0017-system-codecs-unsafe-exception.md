# ADR 0017 — System codecs and the WIC unsafe exception

## Decision

HEIC optimization uses the HEIF and HEVC codecs installed on Windows, accessed
through Windows Imaging Component (WIC). The application does not ship an HEVC
codec. The backend reports that HEIC is unavailable on macOS and Linux.

The workspace denies unsafe Rust. The Windows-only module of
`svelpix-syscodec` is the sole exception. It uses Microsoft's `windows` crate
for COM bindings. Every unsafe block documents the requirements for its calls.
The public API exposes byte buffers, RGB pixels with dimensions, and errors.
It exposes no COM handles or filesystem operations.

COM initialization is balanced on the calling thread, including when
`CoInitializeEx` returns `S_FALSE`. A thread with an existing incompatible
apartment uses that apartment without uninitializing it. Interface values
release their references before the apartment guard drops. WIC receives bounded
buffers and its HRESULT errors reach the caller. A cached round-trip probe
checks that the installed extensions support both encoding and decoding.

## Consequences

The safe codec layer owns the HEIF parser, resource checks and container
rewrites. The runtime still owns verified writes. A future platform backend
can provide the same safe API with its own audited implementation. Windows CI
without the Store extensions reports a skip for tests needing actual WIC
encoding. Set `SVELPIX_REQUIRE_HEIC=1` to treat codec unavailability as a test
failure on a machine configured for HEIC.
