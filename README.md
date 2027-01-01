<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="media/svelpix-horizontal-dark.svg">
    <img src="media/svelpix-horizontal-light.svg" width="420" alt="Svelpix">
  </picture>
</p>

<p align="center">
  <strong>Smaller photos, the same picture, and your originals stay untouched.</strong>
</p>

<p align="center">
  <a href="https://github.com/sn4k3/Svelpix/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/sn4k3/Svelpix?include_prereleases&sort=semver"></a>
  <a href="https://github.com/sn4k3/Svelpix/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/sn4k3/Svelpix/total"></a>
  <a href="https://github.com/sn4k3/Svelpix/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/sn4k3/Svelpix/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/sn4k3/Svelpix/actions/workflows/security.yml"><img alt="Security" src="https://github.com/sn4k3/Svelpix/actions/workflows/security.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-blue"></a>
  <br>
  <a href="#install"><img alt="Platforms: Windows, Linux, macOS" src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-555"></a>
  <a href="rust-toolchain.toml"><img alt="Rust 1.100+" src="https://img.shields.io/badge/rust-1.100%2B-orange?logo=rust"></a>
  <a href="docs/LOCALIZATION.md"><img alt="12 languages" src="https://img.shields.io/badge/languages-12-8a63d2"></a>
  <a href="docs/MCP.md"><img alt="MCP server" src="https://img.shields.io/badge/MCP-stdio%20server-6e56cf"></a>
  <a href="docs/PRIVACY.md"><img alt="Offline, no telemetry" src="https://img.shields.io/badge/privacy-offline%2C%20no%20telemetry-2ea44f"></a>
</p>

<p align="center">
  <a href="docs/COMPATIBILITY.md#format-jpeg"><img alt="JPEG: lossless + quality" src="https://img.shields.io/badge/JPEG-lossless%20%2B%20quality-2ea44f"></a>
  <a href="docs/COMPATIBILITY.md#format-png"><img alt="PNG: lossless" src="https://img.shields.io/badge/PNG-lossless-2ea44f"></a>
  <a href="docs/COMPATIBILITY.md#format-gif"><img alt="GIF: lossless" src="https://img.shields.io/badge/GIF-lossless-2ea44f"></a>
  <a href="docs/COMPATIBILITY.md#format-webp"><img alt="WebP: lossless + quality" src="https://img.shields.io/badge/WebP-lossless%20%2B%20quality-2ea44f"></a>
  <a href="docs/COMPATIBILITY.md#format-tiff"><img alt="TIFF: lossless" src="https://img.shields.io/badge/TIFF-lossless-2ea44f"></a>
  <a href="docs/COMPATIBILITY.md#format-avif"><img alt="AVIF: quality" src="https://img.shields.io/badge/AVIF-quality-2ea44f"></a>
  <a href="docs/COMPATIBILITY.md#format-jpeg-xl"><img alt="JPEG XL: lossless + quality" src="https://img.shields.io/badge/JPEG%20XL-lossless%20%2B%20quality-2ea44f"></a>
  <a href="docs/COMPATIBILITY.md#format-heic"><img alt="HEIC: system codecs" src="https://img.shields.io/badge/HEIC-system%20codecs-dfb317"></a>
  <a href="docs/COMPATIBILITY.md#format-svg"><img alt="SVG: optimize + render" src="https://img.shields.io/badge/SVG-optimize%20%2B%20render-2ea44f"></a>
  <a href="docs/COMPATIBILITY.md#format-ico"><img alt="ICO: lossless + create" src="https://img.shields.io/badge/ICO-lossless%20%2B%20create-2ea44f"></a>
  <a href="docs/COMPATIBILITY.md#icns"><img alt="ICNS: lossless + create" src="https://img.shields.io/badge/ICNS-lossless%20%2B%20create-2ea44f"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="docs/USER_GUIDE.md">User guide</a> ·
  <a href="docs/CLI.md">CLI</a> ·
  <a href="docs/MCP.md">MCP</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

Svelpix is an open-source, offline image optimizer and converter for Windows 11
and 10, Linux and macOS. Drop images or folders onto it to optimize JPEG, PNG, GIF,
WebP, TIFF, AVIF, JPEG XL, SVG, ICO, ICNS and, with the system codecs, HEIC, or to
convert them, as well as BMP, TGA, QOI and Netpbm files, to JPEG, PNG, WebP,
AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO or ICNS. Auto picks the smallest
accepted copy, excluding TIFF, BMP, ICO, ICNS and the source format.
Supported lossless paths preserve pixels. Scored paths measure perceptual
quality before accepting a smaller file. Optimized copies retain their source format. If the file cannot be
processed safely or the savings fall short, the app explains why it skipped it.

The same engine runs in a desktop app, a command line tool and a local
[MCP](https://modelcontextprotocol.io) server for AI agents.

> [!NOTE]
> The Svelpix builds are not code-signed yet, so
> Windows SmartScreen and macOS Gatekeeper may warn on first launch (see
> [Install](#install)). See [docs/ROADMAP.md](docs/ROADMAP.md) for what is
> planned next.

## Screenshots

<p align="center">
  <img src="media/screenshots/desktop-01-main.png" width="49%" alt="The empty queue with the drop zone, profiles, resize and output options">
  <img src="media/screenshots/desktop-02-optimize.png" width="49%" alt="The queue after a batch of 290 photos: session summary, before and after sizes, savings and compression badges">
</p>
<p align="center">
  <img src="media/screenshots/desktop-03-convert1.png" width="49%" alt="The Convert tool: target format, minimum SSIMULACRA2 score, metadata, resize and output options">
  <img src="media/screenshots/desktop-04-convert2.png" width="49%" alt="Converting JPEG photos to JPEG XL: source and target formats, before and after sizes and the status of each file">
</p>
<p align="center">
  <img src="media/screenshots/desktop-05-compare-formats.png" alt="Compare formats for a JPEG photo of a shark, with the original marked by a star, the smallest copy marked by a trophy, and a table sorted by target size">
  <br>
  Compare formats by file size and quality before converting.
</p>
<p align="center">
  <img src="media/screenshots/desktop-06-inspect.png" width="60%" alt="The Inspect window for a JPEG photo: preview, file and image properties, compression, encoder and whether it can be optimized">
</p>
<p align="center">
  <img src="media/screenshots/desktop-07-statistics.png" alt="Statistics for the session and the local history: results, space saved, lossless versus re-encoded share and per-photo savings">
</p>
<p align="center">
  <img src="media/screenshots/desktop-08-compare-quality1.jpg" alt="Comparing the original and the optimized copy with a slider">
</p>
<p align="center">
  <img src="media/screenshots/desktop-08-compare-quality2.jpg" alt="Side-by-side comparison with linked zoom and pan">
</p>

## Why Svelpix

Photo libraries are large, and most compressors make you pick a quality
number. Svelpix picks it for you, per image, from a measured quality score. Its
first rule is to do no harm:

- **Originals are never modified by default.** Copies are saved next to each
  photo with a suffix, or in a folder you choose. Explicit replacement
  (desktop switch, CLI `--replace --yes` or authorized MCP request) defaults
  to a verified backup and a recovery journal
  ([ADR 0012](docs/adr/0012-in-place-replacement.md)).
- **HDR is never silently downgraded.** Supported Ultra HDR JPEGs are optimized with
  the gain map kept byte-for-byte and the HDR result checked as well as the
  SDR image ([ADR 0016](docs/adr/0016-ultra-hdr-gain-maps.md)); this includes
  files from Google's reference encoder (ISO 21496-1 metadata). Other
  gain-map variants (including unsupported Adobe and Apple layouts) are
  skipped. Motion photos are optimized only in the standard Motion Photo 1.0
  layout, with the video kept byte-for-byte; other motion layouts are
  skipped. They are never re-encoded as plain SDR JPEGs.
- **Metadata follows format-specific preservation rules.** Colour profiles and
  orientation are kept on supported paths. JPEG camera debug data such as
  Qualcomm `QTI Debug Metadata` is removed by default. A file signed with a
  C2PA Content Credential (a vivo camera JPEG, PNG, TIFF, SVG, JPEG XL or HEIC)
  is rewritten only with an explicit
  [unsigned-copy opt-in](docs/USER_GUIDE.md#content-credentials), and the
  copy then has no credential.
- **It works offline.** No account and no telemetry. The only network
  request is an update check you can turn off.

## Features

| Area | Status |
| --- | --- |
| [Compare formats](docs/USER_GUIDE.md#comparing-conversion-formats) | Compare file sizes, quality scores and before/after previews for one image in the desktop app. |
| JPEG (baseline and progressive, 8-bit, gray or YCbCr) | Lossless transcoding (pixel-exact) and adaptive lossy recompression with SSIMULACRA2 validation |
| Ultra HDR JPEG (gray or RGB gain map) | Optimized, gain map kept byte-for-byte, HDR result checked (RGB tested on synthetic files and vivo X200 Ultra photos) |
| Motion Photo 1.0 (JPEG + MP4) | Optimized, video kept byte-for-byte (tested on synthetic files only) |
| [Custom profiles](docs/USER_GUIDE.md#saving-a-custom-profile) | Adjustable quality and minimum score for scored formats, with an optional quality of its own for each format. Subsampling, quantization tables and progressive mode are JPEG only. |
| Other HDR gain-map JPEGs | Detected and **skipped** |
| CMYK, 12-bit, arithmetic-coded, lossless or hierarchical JPEG | Detected and skipped |
| Static PNG | Lossless copies in every profile, with full-depth pixel verification and retained chunks copied byte-for-byte |
| Animated PNG (APNG) | Lossless optimization keeps exact samples and animation controls. Convert between APNG, GIF and animated WebP. |
| GIF (still or animated) | Lossless copies with frame pixels, palettes, transparency, disposal, delays, looping and comments preserved. Unrecognized or unsupported extensions are skipped. |
| WebP (still or animated) | Exact lossless VP8L or quality-scored VP8 with exact alpha. Animation optimization preserves frame rectangles and timing and scores every displayed canvas. Animated WebP converts to GIF or exact APNG. |
| TIFF and BigTIFF | Lossless Deflate for supported single-image files, preserving tags and byte order. Multi-page files are optimized page by page with every page kept; converting and resizing them is refused. |
| BMP | Inspect and convert still BMP files. The optimization queue skips them. |
| Static AVIF | Same-format optimization for supported SDR images under scored profiles. Transparency is kept exactly, both when optimizing and when converting to AVIF (8-bit alpha, up to 35.6 megapixels). |
| Static JPEG XL | Exact modular or quality-scored VarDCT copies for supported SDR images |
| HEIF/HEIC | Scored optimization of supported HEVC stills and grids through the system codecs: Microsoft's HEIF and HEVC Store extensions on Windows, ImageIO on macOS, libheif with its libde265 and x265 plugins on Linux |
| SVG and SVGZ | Removes editor leftovers, comments and white space and shortens numbers, checked element by element and by drawing both. Converts to any raster format at a chosen size. Nothing outside the file is read; scripted files are not optimized. |
| ICO | Lossless optimization of the pictures inside, keeping every size. Creates icons with the usual sizes from a picture. |
| ICNS | Lossless optimization of the PNG pictures inside, with JPEG 2000 and older pictures kept as they are. Creates macOS icons (16 to 1024 pixels, with Retina entries) from a picture or an SVG. |
| TGA, QOI and Netpbm (PBM, PGM, PPM, PAM) | Convert sources only, checked strictly. The optimization queue skips them. |

Settings, CLI and MCP can disable individual formats, including JPEG. Every same-format copy uses the source extension and the same minimum-savings policy.
See the [capability table](docs/COMPATIBILITY.md#format-capabilities) for limits and encoder defaults.

| Interface | What it offers |
| --- | --- |
| Desktop app | Drag and drop, add files or folders, queue, profiles, savings preview, largest file size, names and suffixes, pause and cancel, before/after preview, Inspect (properties, compression, tables and metadata of an image), statistics, history, replacement with backups, About with copyable system details |
| File Explorer menu (Windows) | Right-click images or folders to compress or convert them with any profile, inspect an image, or add them to the app's lists. On by default with the installer; under **Show more options** on Windows 11 ([guide](docs/USER_GUIDE.md#right-click-menu-in-windows-file-explorer)) |
| Watched folders | Optimize new images into a separate folder, or replace them with a backup, while the desktop app is open, minimized or hidden in the tray ([guide](docs/USER_GUIDE.md#watched-folders)) |
| CLI | `inspect`, `optimize`, `export` (convert, resize, crop), `validate`, `benchmark`, `watch`, `history`, `journal`, `update`; text or JSON output |
| Local history | SQLite, local only: recognizes earlier outputs, totals, retention, privacy mode, purge |
| MCP server (stdio) | Inspect, validate, dry-run plan, optimize and export jobs (status, paged results, cancel); deny-by-default read, write and replace grants |
| Languages | English, Português (Portugal, Brasil), Español, Français, Deutsch, Italiano, Nederlands, 简体中文, 繁體中文, 日本語, 한국어 |
| Themes | System, Light, Dark |

The full matrix, including every skip reason, is in
[docs/COMPATIBILITY.md](docs/COMPATIBILITY.md).

### Profiles

| Profile | Acceptance rule | Use it for |
| --- | --- | --- |
| Lossless | Decoded pixels bit-identical to the original | Archives where nothing may change |
| Maximum quality | Lossless, or SSIMULACRA2 ≥ 95 | Visually lossless archives |
| Balanced (default) | Lossless, or SSIMULACRA2 ≥ 90 | Everyday photos |
| High compression | Lossless, or SSIMULACRA2 ≥ 85 | Online albums and storage |
| Maximum compression | Lossless, or SSIMULACRA2 ≥ 80 | Large collections where space matters most |
| Web & Sharing | Lossless, or SSIMULACRA2 ≥ 70 | Copies to send or publish, not archives |

Lossless candidates rebuild only the JPEG's entropy coding (optimized Huffman
tables, progressive scans); the image data is untouched. The lossy profiles
also try them and keep whichever valid result is smallest.

A result is kept only if it is at least 1% smaller than the original (by
default at any size; a minimum in KiB can be added).

## Install

### Download the latest version at:

#### https://github.com/sn4k3/Svelpix/releases/latest

### To auto-install on Windows:

- **WinGet:** `winget install -e --id PTRTECH.Svelpix`
- **PowerShell:** `irm https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/install.ps1 | iex`

The script uses WinGet when the package is available, otherwise it downloads
the installer for your processor (x64 or ARM64) from the latest release. It
installs for your user only, with no administrator rights.

### To auto-install on Linux and macOS:

```bash
bash -c "$(curl -fsSL https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/install.sh)"
```

On Linux it installs the package for your distribution (`.deb`, `.rpm` or
Arch), or the AppImage in `~/Applications` when none fits, asking for your
password through `sudo` when a package manager needs it. On macOS it copies the
app to Applications.

Both scripts check every download against the SHA-256 checksum published with
the release and refuse a file that does not match.

### To install a specific or older version:

```powershell
# Windows. Replace x.x.x with the version you want.
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/install.ps1))) -Version x.x.x
```

```bash
# Linux and macOS. Replace x.x.x with the version you want.
bash -c "$(curl -fsSL https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/install.sh)" -- x.x.x
```

Other options: `-List` / `--list` shows the published versions,
`-ListChangelog` / `--list-changelog` the release notes, `-Portable -Path
<folder>` (Windows) extracts the portable ZIP instead, and `--appimage`
(Linux) installs the AppImage even when a native package fits. `-Help` /
`--help` lists everything.

### To uninstall:

```powershell
# Windows
irm https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/uninstall.ps1 | iex
```

```bash
# Linux and macOS
bash -c "$(curl -fsSL https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/uninstall.sh)"
```

Uninstalling removes the app and its start at login entry. Your settings,
history and backups stay in the data folder (the backups may be the only copy
of photos you replaced), and the script tells you where it is.

### Manual install

Download the file for your system from the
[latest release](https://github.com/sn4k3/Svelpix/releases/latest). Each file
has a `.sha256` checksum next to it. From 0.1.1 on, each package also has a
build provenance attestation that proves it was built by this repository's
release workflow: `gh attestation verify <file> -R sn4k3/Svelpix`.

| System | File | How to install |
| --- | --- | --- |
| Windows 11 / 10 (x64 / ARM64) | `svelpix-<version>-windows-x64.msi` / `-arm64.msi` | Run it. Installs for your user only (no administrator rights), adds a Start menu shortcut and puts `svelpix` on your `PATH`. |
| Windows 11 / 10, WinGet | `winget install PTRTECH.Svelpix` | Installs the MSI for your architecture (once the package is accepted in the WinGet repository). |
| Windows 11 / 10 (x64 / ARM64), portable | `svelpix-<version>-windows-x64.zip` / `-arm64.zip` | Extract anywhere and run `svelpix-desktop.exe`. |
| Debian 12, Ubuntu | `svelpix_<version>-1_amd64.deb` / `_arm64.deb` | `sudo apt install ./svelpix_<version>-1_amd64.deb` |
| RHEL 10 and compatible | `svelpix-<version>-1.x86_64.rpm` / `.aarch64.rpm` | `sudo dnf install ./svelpix-<version>-1.x86_64.rpm` |
| Arch Linux | `svelpix-<version>-1-x86_64.pkg.tar.zst` / `-aarch64` | `sudo pacman -U ./svelpix-<version>-1-x86_64.pkg.tar.zst` |
| Other Linux (glibc 2.35+) | `svelpix-<version>-x86_64.AppImage` / `-aarch64` | `chmod +x` the file, then run it. |
| macOS (Intel / Apple Silicon) | `svelpix-<version>-macos-x86_64.dmg` / `-arm64.dmg` | Open the DMG and drag the app to Applications. |

Windows 10 was tested on version 22H2 (x64): installing, updating from 1.2.0,
the File Explorer menu and drag and drop. HEIC and **Start at Windows sign-in**
were not checked there.

Check a download (PowerShell): `(Get-FileHash <file> -Algorithm SHA256).Hash`;
Linux and macOS: `shasum -a 256 -c <file>.sha256`.

The builds are **not code-signed** yet. On Windows, SmartScreen may show
*Windows protected your PC*: choose **More info → Run anyway**. On macOS, the
app is signed ad hoc and not notarized: right-click it in Applications and
choose **Open** the first time. The Linux desktop needs a graphical session
with Vulkan drivers and a desktop portal for file dialogs.

To build from source instead, see [Building from source](#building-from-source).

## Quick start

**Desktop app**

1. Start **Svelpix** (Start menu, applications menu or `svelpix-desktop`).
   Opening it again activates the existing window and adds any supplied paths
   to its queue.
2. By default each optimized copy is saved next to its photo with a `-svelpix`
   suffix (`IMG_0001-svelpix.jpg`). You can change the suffix or choose an
   output folder instead. All choices are remembered.
3. Drop photos or folders onto the window, or use **Add files** / **Add folder**
   (Ctrl+O / Ctrl+Shift+O; Cmd on macOS). You can also paste copied files and
   folders (Ctrl+V).
4. With auto-optimize on (the default), processing starts right away. Each row
   shows the result or the reason it was skipped. Click an optimized row to
   compare it with the original.

Settings are behind the gear button in the title bar (Ctrl+, / Cmd+,). See the
[User guide](docs/USER_GUIDE.md).

**Command line**

```powershell
# What is in these files? (read-only)
svelpix inspect photo.jpg
svelpix inspect --json photo.jpg

# Optimize a folder into a separate output folder (recursive by default)
svelpix optimize D:\Photos\Trip --output D:\Photos\Trip-optimized

# Try first without writing anything
svelpix optimize D:\Photos\Trip --dry-run --profile maximum-compression
```

Exit codes: `0` success (skips are not failures), `1` at least one file
failed, `2` usage error. See [docs/CLI.md](docs/CLI.md).

**MCP (for AI agents)**

```json
{
  "mcpServers": {
    "svelpix": {
      "command": "C:\\path\\to\\svelpix.exe",
      "args": ["mcp", "serve", "--stdio",
               "--allow-read", "D:\\Photos\\Inbox",
               "--allow-write", "D:\\Photos\\Optimized"]
    }
  }
}
```

The server denies access by default. Use `--allow-read` for input folders
or `--allow-read-all` for unrestricted inputs. Copies require `--allow-write`.
Replacement requires `--allow-replace` and an explicit request, and MCP always
keeps verified backups. In the desktop app, **Settings → Integrations → MCP**
builds a configuration you can copy into your client. See [docs/MCP.md](docs/MCP.md).

## Language, theme and settings

- **Language**: *System* by default. Svelpix picks the best supported match for
  your OS languages (for example, `pt-BR` selects Português (Brasil),
  and unsupported languages fall back to English). You can change it in
  Settings; the change applies immediately. The CLI accepts `--language`.
- **Theme**: *System* follows the desktop light/dark mode while the app runs.
  Light and Dark override it.
- **Data folder**: settings, history and backups live in `%APPDATA%\svelpix`
  on Windows, `$XDG_CONFIG_HOME/svelpix` (normally `~/.config/svelpix`) on
  Linux and `~/Library/Application Support/svelpix` on macOS. Set
  `SVELPIX_CONFIG_DIR` to use another folder; the desktop app then runs
  separately from the one using the usual folder. A damaged settings file is
  set aside and defaults are used.

## Privacy

Svelpix does not collect telemetry or require an account. Its only network
request is the update check against GitHub releases, which you can turn off
in Settings → Updates. It reads only the files you give it and writes only
the copies you ask for. See [docs/PRIVACY.md](docs/PRIVACY.md) and
[docs/FILE_SAFETY.md](docs/FILE_SAFETY.md).

## Building from source

Prerequisites (Windows 11 x64):

- Rust via `rustup`. The toolchain is pinned in `rust-toolchain.toml` (1.100.1)
  and installs automatically.
- Visual Studio 2022 Build Tools with the C++ workload (MSVC).
- CMake and NASM on `PATH`. They build the bundled libjpeg-turbo source.

```powershell
cargo build --release --locked
# Binaries: target\release\svelpix.exe, target\release\svelpix-desktop.exe
```

See [docs/BUILDING.md](docs/BUILDING.md#linux-x64-and-arm64) for Linux and
macOS on x64 and ARM64, including the DEB, RPM, Arch, AppImage and DMG
packages.

## Architecture

A Rust workspace with one engine shared by every interface:

```text
svelpix-container  JPEG marker parsing, HDR/motion detection, metadata splice
svelpix-codecs     libjpeg-turbo decode, jpeg-encoder encode, SSIMULACRA2
svelpix-core       identity, policy, inspection, adaptive search, reason codes
svelpix-runtime    discovery, batch scheduling, safe output writer, settings, history
svelpix-i18n       Fluent catalogs, language negotiation, number formatting
svelpix-cli        `svelpix` command line
svelpix-mcp        local MCP server (stdio)
svelpix-desktop    GPUI desktop app
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and the decision records in
[docs/adr/](docs/adr/).

## Documentation

- Users: [User guide](docs/USER_GUIDE.md) · [CLI](docs/CLI.md) · [MCP](docs/MCP.md) ·
  [Compatibility](docs/COMPATIBILITY.md) · [Privacy](docs/PRIVACY.md) ·
  [File safety](docs/FILE_SAFETY.md) · [Support](SUPPORT.md)
- Developers: [Building](docs/BUILDING.md) · [Testing](docs/TESTING.md) ·
  [Benchmarks](docs/BENCHMARKS.md) · [Localization](docs/LOCALIZATION.md) ·
  [Branding](docs/BRANDING.md) · [Releasing](docs/RELEASING.md) ·
  [Licensing](docs/LICENSING.md) · [Roadmap](docs/ROADMAP.md)

## Contributing

Contributions are welcome, including translations. Read
[CONTRIBUTING.md](CONTRIBUTING.md) and the
[Code of Conduct](CODE_OF_CONDUCT.md). Report security issues as described in
[SECURITY.md](SECURITY.md), not in public issues. For help, see
[SUPPORT.md](SUPPORT.md).

## Support the project

Svelpix is free and open source. If it saves you space or time, a donation
helps to keep it maintained:

[![GitHub Sponsors](https://img.shields.io/badge/Donate-Sponsor-red?style=for-the-badge)](https://github.com/sponsors/sn4k3)
[![Donate Ko-fi](https://img.shields.io/badge/Donate-Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/ptrtech)
[![Donate PayPal](https://img.shields.io/badge/Donate-PayPal-blue?style=for-the-badge)](https://www.paypal.com/donate/?hosted_button_id=UQUSF29R32L5U)

## License

Svelpix's own code and documentation are licensed under the
[Apache License 2.0](LICENSE). Third-party components keep their own licenses;
see [NOTICE](NOTICE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
This software is based in part on the work of the Independent JPEG Group.

## Credits

Built on [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) (via
[gpui-kit](https://github.com/longbridge/gpui-kit)),
[libjpeg-turbo](https://libjpeg-turbo.org/), the `jpeg-encoder` crate,
`ssimulacra2-rs`, [Lucide](https://lucide.dev) icons,
[Project Fluent](https://projectfluent.org/) and the official Rust
[MCP SDK](https://github.com/modelcontextprotocol/rust-sdk).
