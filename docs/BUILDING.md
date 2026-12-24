# Building

## Windows 11 x64 (primary, verified)

Prerequisites:

| Tool | Notes | Verified with |
| --- | --- | --- |
| rustup | The toolchain is pinned in `rust-toolchain.toml` and installed on first use | Rust 1.100.1 |
| Visual Studio 2022 Build Tools | "Desktop development with C++" workload (MSVC + Windows SDK). Found automatically; `cl` does not need to be on `PATH` | — |
| CMake ≥ 3.16 | Builds libjpeg-turbo and libjxl from source | CMake 4.4.4 |
| LLVM and Ninja | Bundled libjxl uses `clang-cl` with Ninja on MSVC. Rust bindings use `libclang`. The MSVC STL sets a minimum Clang version (Clang 22 or newer for MSVC 14.52) | LLVM 23.1.7 |
| NASM | Required: SIMD is mandatory (`require-simd`) | NASM 2.16.01 |

Use a Visual Studio Developer PowerShell so the MSVC linker precedes any GNU
linker from tools such as Strawberry Perl. Add LLVM for this terminal only.

```powershell
$env:Path = 'C:\Program Files\LLVM\bin;' + $env:Path
Get-Command clang-cl, link.exe, ninja
cargo build                     # debug
cargo build --release           # optimized (thin LTO)
cargo run -p svelpix-desktop      # desktop app
cargo run -p svelpix-cli -- --help
```

Outputs: `target\<profile>\svelpix.exe`, `svelpix-desktop.exe` and
`svelpix_shell.dll`. The desktop app needs the DLL beside it for the Explorer
menu. `cargo run -p svelpix-desktop` alone does not put it there, so run
`cargo build` (with the same profile) first, and again after changing
`svelpix-shell`.
Release builds of the desktop app use the Windows GUI subsystem (no console
window).

### Local builds in synced folders

Cargo automatically places intermediate builds, dependencies, tests and
incremental caches under `$CARGO_HOME/artifacts/svelpix/{workspace-path-hash}`.
Cargo home defaults to `~/.cargo`. Each checkout gets its own directory.
The same configuration applies to Cargo invocations from an IDE.
Final binaries and debug symbols still go to `target` by default.

To keep **all** outputs local, use a dedicated PowerShell 7 terminal
in the repository root. Run the first command once per session.

```powershell
./scripts/use-local-target.ps1
cargo build --release
cargo metadata --no-deps --format-version 1 | ConvertFrom-Json | Format-List target_directory,build_directory
```

The script sets `CARGO_TARGET_DIR` for that terminal and its child processes.
Close it before working on another project. An already running IDE does
not inherit the terminal setting. For the IDE, set `CARGO_TARGET_DIR`
in the project's Cargo environment to the path printed by the script.
Run the script again after moving the checkout to get the new path.

### Notes

After installing LLVM or changing `PATH`, restart RustRover or VS Code and
fully quit and restart JetBrains Toolbox if it launched the IDE. Running
processes retain their old environment. If the build reports `failed to run
custom build command for jxl-codec-sys` and CMake cannot resolve
`CMAKE_C_COMPILER clang-cl`, restart the IDE and rerun the build.

A configure step that failed once can leave a stale CMake cache in the shared
build directory. CMake then resets its options on the next run and fails with
`Could NOT find GTest`. Remove the stale build and rerun:

```powershell
cargo clean -p jxl-codec-sys
cargo clean -p jxl-codec-sys --release
```

The same build includes the codecs listed in [Compatibility](COMPATIBILITY.md#format-capabilities).
HEIC support uses the system codecs at run time and needs nothing at build time: the Microsoft Store codecs on Windows, ImageIO on macOS, and libheif (`libheif.so.1`) with its libde265 and x265 plugins on Linux.

- `.cargo/config.toml` links the C runtime statically on MSVC
  ([ADR 0004](adr/0004-static-msvc-crt.md)). libjxl also uses the static CRT.
- Dependencies are optimized (`opt-level = 2`) even in debug builds, so
  codecs and metric run at usable speed.
- `Cargo.lock` is committed. Use `--locked` for reproducible builds.

## Linux x64 and ARM64

Use the pinned Rust toolchain on Debian 12, once per architecture. The
dependencies script installs the compiler, GPUI libraries, packaging tools
and an X11 test environment. Run it in a clean build machine or container.

```bash
sudo bash scripts/install-linux-deps.sh
cargo test --locked --workspace
cargo build --locked --release --workspace
python3 scripts/package-unix.py
dbus-run-session -- xvfb-run -a bash scripts/check-linux-packages.sh dist
```

The packager uses Python 3.11 or newer. It reads `target/release` by default.
Use `--bin-dir` to point to a different release directory and `--out-dir` for
a dedicated output directory. Use one output directory per architecture.
For a cross-build, pass `--arch aarch64` or `--arch x86_64` and install the
corresponding Debian multiarch libraries and GNU binutils. The script checks
the actual ELF machine ID before staging binaries.

| Output | Target | Install or run |
| --- | --- | --- |
| `.deb` | Debian 12, compatible Ubuntu systems | `sudo apt install ./<file>.deb` |
| `.rpm` | RHEL 10 and compatible desktop systems | `sudo dnf install ./<file>.rpm` |
| `.pkg.tar.zst` | Arch Linux x86_64 or Arch Linux ARM aarch64 | `sudo pacman -U ./<file>.pkg.tar.zst` |
| `.AppImage` | Linux with glibc 2.35 or newer | `chmod +x <file>.AppImage`, then run it |

The desktop needs a graphical session, Vulkan drivers and a desktop portal
for file dialogs. The AppImage bundles the XKB libraries and uses host
graphics, font and display services. Use `--appimage-extract-and-run` if
FUSE is unavailable. The AppImage build fetches a pinned Type 2 runtime
and its license and verifies their SHA-256 digests before assembly. It then
embeds the update information (`gh-releases-zsync`, latest release) and
writes a `.zsync` file next to the AppImage for AppImageUpdate.
Native packages install both executables in `/usr/bin` and register the
desktop as an image viewer option.

## macOS x64 and ARM64

Build on an Apple Silicon Mac (or an Intel Mac) with Xcode command line
tools and the pinned Rust toolchain. The release workflow builds both
architectures on Apple Silicon and cross-compiles x64 (see below). The script checks the Mach-O
architecture with `lipo` and uses `iconutil`, `codesign` and `hdiutil`.
It needs Python 3.11 or later and renders the icons with `rsvg-convert`
when it is installed, otherwise with `resvg`. On Intel Macs Homebrew has
no prebuilt `librsvg`, so `resvg` through cargo is much faster.

```bash
brew install cmake nasm
cargo install resvg --version 0.51.0 --locked
cargo test --locked --workspace
cargo build --locked --release --workspace
python3 scripts/package-unix.py
cd dist && shasum -a 256 -c ./*.sha256
```

To build the x64 DMG on Apple Silicon (tests run on arm64; the x64 build
runs under Rosetta 2):

```bash
rustup target add x86_64-apple-darwin
cargo build --locked --release --workspace --target x86_64-apple-darwin
target/x86_64-apple-darwin/release/svelpix --version
python3 scripts/package-unix.py --arch x86_64 --bin-dir target/x86_64-apple-darwin/release
```

Mount the DMG and drag the app to Applications. The CLI is inside the
bundle at `Contents/MacOS/svelpix`. Finder can send images matching the registered document types to the
running app. These internal builds use ad hoc signatures and have no
Developer ID or Apple notarization. Gatekeeper may block downloaded builds.

## Desktop launches

Only the desktop acquires a per-user OS lock. A second launch sends absolute
paths to the existing window, or requests activation when given no paths.
The CLI and MCP server remain independent. Each session has a private inbox
so interrupted launches cannot replay requests after restart.

## Checks

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/check-branding.ps1
cargo deny check     # needs: cargo install --locked cargo-deny
```
