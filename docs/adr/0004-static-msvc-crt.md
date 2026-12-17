# ADR 0004: Static MSVC C runtime on Windows

Status: Accepted (Gate A)

## Context

The libjpeg-turbo CMake build used by `turbojpeg-sys` compiles with `/MT` (the
static C runtime). Rust on `x86_64-pc-windows-msvc` links the dynamic runtime
(`/MD`) by default. Linking both failed with `LNK4098` (defaultlib `LIBCMT`
conflicts).

## Decision

Set `-C target-feature=+crt-static` for MSVC targets in `.cargo/config.toml`.

## Consequences

- The binaries do not need the Visual C++ Redistributable, which helps the
  clean-machine requirement (DIST-01; still to be verified on a clean machine).
- All native code in the process uses the static runtime. Any future native
  dependency must be built the same way.
- C runtime security updates arrive by rebuilding Svelpix, not through Windows
  Update.
- The setting applies to every crate in the workspace build, including GPUI.
  The desktop app was rebuilt and run successfully with it.
