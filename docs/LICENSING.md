# Licensing

## Project license

All original Svelpix code and documentation are under the **Apache License 2.0**
(`LICENSE`, the unmodified official text from apache.org). Every crate sets
`license = "Apache-2.0"` through the workspace. There is no CLA; contributions
are inbound = outbound (see CONTRIBUTING.md). The copyright holder and
publisher is **PTRTECH** (NOTICE, `branding.toml` `[distribution] publisher`).

## Dependency policy (`deny.toml`)

- Allowed: 0BSD, Apache-2.0 (also with LLVM-exception), BSD-2-Clause,
  BSD-3-Clause, BSL-1.0, CC0-1.0, ISC, MIT, MIT-0, Unicode-3.0, Unlicense, Zlib.
- Reviewed exceptions, per crate: IJG (`jpeg-encoder`), MPL-2.0 (`option-ext`,
  `dwrote`, `cbindgen`). The reasons are in
  [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md).
- Dual or tri-licensed crates with a GPL or LGPL option (`self_cell`, `r-efi`)
  are used under their permissive option.
- Sources: crates.io only. No git dependencies, no wildcard versions.
- Multiple versions of a crate are allowed (the GPUI graph needs them).

Verified on the Gate A dependency graph:

```text
cargo deny check licenses bans sources   → ok
cargo deny check advisories              → ok
```

CI runs both (`.github/workflows/security.yml`), on a weekly schedule as well.

The audit policy has no advisory exceptions. The Linux dependency graph uses
patched `zbus` 5.19.3 and 6.12.0, `zvariant` 5.15.2 and `zgvariant` 2.1.0. These
updates address RUSTSEC-2026-0740, RUSTSEC-2026-0741, RUSTSEC-2026-0751 and
RUSTSEC-2026-0752, and allow removal of the temporary
[RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724) exception.

## Native components (outside Cargo's license metadata)

| Component | Version | How it is built | License | Obligations |
| --- | --- | --- | --- | --- |
| libjpeg-turbo | 3.1.0 | Source bundled in `turbojpeg-sys` 1.2.0, built with CMake and NASM, statically linked | IJG, BSD-3-Clause, Zlib | IJG statement in documentation; BSD text with binaries (both in THIRD_PARTY_NOTICES.md and NOTICE) |
| MSVC C runtime | toolchain | Statically linked (`+crt-static`) | Microsoft redistribution terms for the VC++ runtime | Terms not yet confirmed (see open items) |

The security workflow checks that the libjpeg-turbo entry stays in sync with
`Cargo.lock`.

## Codec patents

The build includes the JPEG, PNG, GIF, WebP, TIFF (with fax Group 4), AVIF,
JPEG XL, TGA, QOI and Netpbm codecs and an SVG renderer, listed in
[THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md). No HEVC codec is
included. HEIC uses codecs already installed on the system: Microsoft's Store
extensions on Windows, ImageIO on macOS, and libheif with its plugins on
Linux, loaded at run time only if present. Any future codec gets its own
license and patent review.

## Assets

The project's own artwork (logo, symbol, wordmarks and the empty-queue
illustration) is in `crates/svelpix-desktop/assets/` and `media/`.
The desktop app uses the system font (no fonts are bundled) and the Lucide
1.43.0 icons shipped in `gpui-kit-assets` (the File Explorer menu embeds
recoloured copies of six of them): ISC, with the Feather-derived icons
under MIT. Both texts are in
[THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md). Test images are generated
in code.

## Open items

- Only the Windows portable ZIPs carry an SBOM
  (`scripts/package-portable.ps1`); the Linux and macOS packages have none.
- Confirm the MSVC runtime redistribution terms for static linking.
