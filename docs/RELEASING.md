# Releasing

**Version 0.1.0 is prepared but not published.** Releases need
explicit owner authorization. Agents and contributors must not create tags,
GitHub releases, or registry or store listings.

## Release gates (all required)

- [ ] Owner authorization for this specific release.
- [x] Final name approved and cleared: `provisional = false`,
      `public_name_cleared = true` (owner, 2026-12-17; see [BRANDING.md](BRANDING.md)).
- [ ] Gate C acceptance tests passed with recorded evidence (see ROADMAP).
- [ ] Private security reporting route enabled and listed in SECURITY.md;
      Code of Conduct reporting route configured.
- [x] Publisher / copyright holder named in NOTICE (PTRTECH).
- [ ] Licensing audit for every shipped target complete; THIRD_PARTY_NOTICES.md
      regenerated and reviewed; SBOM produced.
- [ ] Clean-machine smoke test on Windows 11 x64 (DIST-01).
- [x] CHANGELOG entry moved from `Unreleased` to the version, with the date
      (0.1.0, 2026-12-17; change the date if the release day differs).
- [ ] Repository `sn4k3/Svelpix` made public only after the gates above; the
      README badges (release, downloads, CI, security) stay blank while it is
      private.
- [x] Release-day docs: the supported-versions table in SECURITY.md, the
      wording in SUPPORT.md, and the README install table checked against the
      file names the packaging scripts produce (2026-12-17).
- [x] Screenshots of the desktop app added to `media/` and the README (2026-12-17).

## Draft workflow

`.github/workflows/release.yml` (manual `workflow_dispatch`, read-only
permissions):

1. Validates that the `version` input is SemVer and equals the workspace
   version in `Cargo.toml`.
2. Runs the branding check and the full test suite.
3. Runs `scripts/package-portable.ps1 -OutDir dist`, which builds
   `svelpix.exe` and `svelpix-desktop.exe` in release mode and stages a portable
   ZIP labeled **unsigned** with LICENSE, NOTICE, THIRD_PARTY_NOTICES.md, the
   README and a CycloneDX 1.5 SBOM (`sbom.cdx.json`). It runs
   `svelpix --version` from the staged folder and writes a SHA-256 checksum
   file.
4. (The same script builds the bundle locally; use `-NoBuild` to reuse
   `target/release`. The default output `dist/` is ignored by Git.)
5. Calls `.github/workflows/unix.yml` to test and package Linux and macOS
   on native x64 and ARM64 runners. The [build instructions](BUILDING.md#linux-x64-and-arm64)
   cover the four Linux formats and the ad hoc signed macOS app in a DMG.
   The workflow keeps the packages and SHA-256 checksums as internal
   artifacts for seven days. It never creates a release.
6. A separate job runs the public-release identity gate
   (`check-branding.ps1 -RequirePublicRelease`); it passes since the name was
   cleared (2026-12-17).

## Still to do before the first public release (Gate C)

- Per-user installer: build it and verify install, upgrade and uninstall.
- Code signing with real credentials. Until then, artifacts are labeled
  unsigned. Signatures are never faked.
- A protected release environment with required reviewers (owner-side GitHub
  setting).
- Check that artifacts exclude private samples, logs and development files.

## Per-user installer (MSI)

`installer/windows/Package.wxs` with `en-US.wxl`, built by
`scripts/package-msi.ps1` (WiX v4+ `wix` tool) into one unsigned MSI for all
languages. The installer shows no dialogs (only progress), and the app picks
its language at run time (system language, or Settings), so there is nothing
to translate per MSI. Per-user scope, no administrator rights: installs to
`%LOCALAPPDATA%\Programs\<slug>`, adds a Start menu shortcut and the folder to
the user `PATH`, and nothing else (no file associations, shell extensions or
services). Upgrades replace older versions through the `installer_upgrade_code`
in `branding.toml`; downgrades are refused. Uninstall removes the program
files, shortcut, `PATH` entry and the `HKCU\Software\<slug>\Installer` key; it
never touches settings, history, backups or photos. The publisher shown is
`[distribution] publisher` from `branding.toml` (PTRTECH).

Component GUIDs are derived by the script (UUID v5 of the slug and component id in the
upgrade-code namespace), because per-user components with HKCU key paths
cannot use WiX's generated GUIDs. They stay stable across builds and change
when the installation slug or upgrade code changes.

Verified 2026-12-14 (WiX 7.0.1, Windows 11, development machine, silent
`msiexec /qn` with verbose logs):

- `wix msi validate`: no errors; ICE91 warnings only (expected
  for a per-user-only package).
- en-US 0.1.0 install: all eight files under `%LOCALAPPDATA%\Programs\svelpix`,
  `svelpix --version` runs from there, Start menu shortcut targets the desktop
  app, one user `PATH` entry, installed-apps entry "Svelpix 0.1.0" with the
  description and no Modify button.
- Upgrade to a 0.1.1 test build: one entry (0.1.1), still one `PATH` entry.
- Installing 0.1.0 over 0.1.1: refused (exit 1603, "A newer version of Svelpix
  is already installed").
- Uninstall: folder, shortcut, `HKCU\Software\svelpix` and the installed-apps
  entry removed, user `PATH` identical to before installation.
- (These runs used per-language MSIs; since 2026-12-17 there is a single
  MSI built from the same `Package.wxs` and the en-US strings.)

Not yet verified: the interactive installer UI, a clean machine without
development tools, signing (the MSI is unsigned).

## SBOM

`sbom.cdx.json` lists every crate reachable through normal (non-dev,
non-build) dependencies of `svelpix-cli` and `svelpix-desktop` for
`x86_64-pc-windows-msvc`, resolved from `Cargo.lock` by `cargo metadata
--locked`, with version, `pkg:cargo` purl and the declared license
expression. It also lists the C libraries compiled into the programs
(libjpeg-turbo through `turbojpeg-sys`, SQLite through `libsqlite3-sys`);
their versions are kept in the script and must match THIRD_PARTY_NOTICES.md.
Declared licenses are as published by each crate; they are not a legal
review.

## Versioning

SemVer. The workspace version is in `Cargo.toml` (`[workspace.package]`).
Experimental capabilities are labeled as such in the changelog and the UI.
