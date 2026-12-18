# Releasing

**Version 0.1.0 was published on 2026-12-18** (WinGet pull request microsoft/winget-pkgs#510120). Releases need
explicit owner authorization. Agents and contributors must not create tags,
GitHub releases, or registry or store listings. The release workflow can
create a **draft** release when the owner asks for it; publishing the draft
(which creates the tag) stays the owner's act.

## Release gates (all required)

- [x] Owner authorization for this specific release.
- [x] Final name approved and cleared: `provisional = false`,
      `public_name_cleared = true` (owner, 2026-12-17; see [BRANDING.md](BRANDING.md)).
- [x] Gate C accepted by the owner for 0.1.0 (2026-12-17): the automated
      gate passes and the evidence is in the ROADMAP; the open items (real
      device samples, HDR calibration, CJK review) move past 0.1.0, and the
      docs limit every claim to the tested files.
- [x] Private security reporting route enabled and listed in SECURITY.md;
      Code of Conduct reporting route configured (2026-12-17).
- [x] Publisher / copyright holder named in NOTICE (PTRTECH).
- [x] Code signing decided: releases ship unsigned (owner, 2026-12-17).
- [x] WiX OSMF fee: does not apply (owner, 2026-12-17).
- [x] Licensing audit for every shipped target (Windows, Linux, macOS;
      2026-12-17): THIRD_PARTY_NOTICES.md reviewed, including the Linux-only
      ISC crates and the libraries bundled in the AppImage; `cargo deny check`
      passes; the portable ZIP carries a CycloneDX SBOM (536 components).
- [x] CHANGELOG entry moved from `Unreleased` to the version, with the date
      (0.1.0, 2026-12-17; change the date if the release day differs).
- [x] `CITATION.cff` `version` and `date-released` match the release
      (0.1.0, 2026-12-17; update both with the CHANGELOG date).
- [x] Repository `sn4k3/Svelpix` made public only after the gates above; the
      README badges (release, downloads, CI, security) stay blank while it is
      private.
- [x] Release-day docs: the supported-versions table in SECURITY.md, the
      wording in SUPPORT.md, and the README install table checked against the
      file names the packaging scripts produce (2026-12-17).
- [x] Screenshots of the desktop app added to `media/` and the README (2026-12-17).

## Draft workflow

`.github/workflows/release.yml` (manual `workflow_dispatch`, read-only
permissions except the optional draft job):

1. Validates that the `version` input is SemVer and equals the workspace
   version in `Cargo.toml`.
2. Runs the branding check and, on x64, the full test suite (in release mode
   with the package build's flags, so the build reuses the compiled code).
3. For Windows x64 and ARM64 (matrix; ARM64 is cross-compiled on the x64
   runner, so its tests and `--version` smoke test cannot run there), installs
   WiX 7.0.1, accepts its EULA (`wix eula accept wix7`) and runs
   `scripts/package-msi.ps1 -Arch <arch> -OutDir dist`. That calls
   `scripts/package-portable.ps1`, which builds `svelpix.exe` and
   `svelpix-desktop.exe` in release mode and stages a portable ZIP labeled
   **unsigned** with LICENSE, NOTICE, THIRD_PARTY_NOTICES.md, the README and a
   CycloneDX 1.5 SBOM (`sbom.cdx.json`), runs `svelpix --version` from the
   staged folder when the host can, then builds the MSI. Every file gets a
   SHA-256 checksum file.
4. (The same scripts build locally; `-Arch arm64` needs the MSVC ARM64 build
   tools and `rustup target add aarch64-pc-windows-msvc`; use `-NoBuild` on the
   portable script to reuse `target/<triple>/release`. The default output
   `dist/` is ignored by Git.)
5. Calls `.github/workflows/unix.yml` to test and package Linux (native x64
   and ARM64 runners) and macOS (both on Apple Silicon: ARM64 is tested
   there, x64 is cross-compiled and smoke-tested through Rosetta 2). The [build instructions](BUILDING.md#linux-x64-and-arm64)
   cover the four Linux formats and the ad hoc signed macOS app in a DMG.
   The workflow keeps the packages and SHA-256 checksums as internal
   artifacts for seven days.
6. A separate job runs the public-release identity gate
   (`check-branding.ps1 -RequirePublicRelease`); it passes since the name was
   cleared (2026-12-17).
7. A job signs build provenance attestations (Sigstore, through
   `actions/attest-build-provenance`) for every package: the ZIPs, MSIs,
   DEB, RPM, Arch, AppImage and DMG files. Anyone can check that a file came
   from this workflow and commit with `gh attestation verify <file> -R
   sn4k3/Svelpix`. 0.1.0 was released before this job existed and has none.
8. With `create_draft` ticked, and only from `main`, a last job waits for
   every build and the attestations, downloads all artifacts (each file with its `.sha256`) and
   creates the draft release `vX.Y.Z` on the built commit, titled with the
   display name and with the CHANGELOG section as notes
   (`scripts/release-notes.ps1`). It is the only job with `contents: write`,
   fails if a release with that tag already exists, and never publishes.

To release: run the workflow with the version and `create_draft`, check the
draft at the repository's Releases page (notes, 28 files), then **Publish
release** (not a prerelease, set as latest). Publishing creates the tag and
starts the WinGet workflow. Without `create_draft`, the same draft can be made
by hand from the run's artifacts:

```powershell
gh run download <run-id> -R sn4k3/Svelpix -D $dir
./scripts/release-notes.ps1 -Version X.Y.Z > notes.md
gh release create vX.Y.Z -R sn4k3/Svelpix --draft --target <sha> --title "Svelpix X.Y.Z" --notes-file notes.md (Get-ChildItem $dir -Recurse -File).FullName
```

## Install scripts

`scripts/install.ps1`, `scripts/install.sh`, `scripts/uninstall.ps1` and
`scripts/uninstall.sh` are fetched from the `main` branch by the one-line
commands in the README, so they only work once the repository is public and a
release exists. They carry their own copy of the repository, display name,
slug and WinGet id; `scripts/check-branding.ps1` fails if those differ from
`branding.toml`. They pick assets by the file names the packaging scripts
produce and refuse any file without a matching `.sha256`.

After publishing a release, run each one once on a clean machine or VM
(Windows: `irm … | iex`; Ubuntu or Fedora: `bash -c "$(curl …)"`) and its
uninstall counterpart. Checked before 0.1.0 (2026-12-17): syntax,
shellcheck, PowerShell 5.1 and 7, and the list, changelog and error paths
against another public repository; a real install was not possible yet.

## WinGet

Package identifier `PTRTECH.Svelpix` (`[distribution] winget_id` in
`branding.toml`).

1. Publish a GitHub release (tag `vX.Y.Z`, not a prerelease) with
   `svelpix-X.Y.Z-windows-x64-unsigned.msi` and, optionally,
   `-arm64-unsigned.msi` attached, from the release workflow artifacts.
2. `.github/workflows/winget.yml` runs on `release: published` (or manually
   with a tag). It downloads those MSIs, and `scripts/winget-manifest.ps1`
   writes the version, default-locale and installer manifests (schema 1.12.0,
   per-user WiX installers, SHA-256 and ProductCode per architecture). They
   are kept as the `winget-manifests` artifact.
3. The job runs in the `release` environment, so its required reviewers
   approve each submission. With the `WINGET_TOKEN` secret (stored in that
   environment; a classic token with the `public_repo` scope), it runs the pinned, hash-checked wingetcreate
   1.28.1.0 `submit`, which forks microsoft/winget-pkgs under the token's
   owner and opens the pull request. Without the secret, or while the
   repository is private, nothing is submitted. A manual run submits only
   with `submit: true`.

The first version of a package is reviewed by the WinGet moderators; later
versions are usually merged automatically when validation passes. Local
check: `winget validate --manifest <folder>` (passed 2026-12-17 for 0.1.0 with
locally built MSIs).

WiX 6 and later require accepting the WiX OSMF EULA. The Open Source
Maintenance Fee does not apply to this project (owner decision, 2026-12-17).

## Still to do before the first public release (Gate C)

- Nothing else beyond the gates above. The protected `release` environment
  (required reviewer, `v*` tags, `WINGET_TOKEN`) exists since 2026-12-17.

Artifact content checked 2026-12-17 (portable ZIP x64): only the two
programs, LICENSE, NOTICE, README, THIRD_PARTY_NOTICES.md and the SBOM. The
packaging script remaps build paths (`--remap-path-prefix`), so the
binaries carry no user name or checkout folder; tracked files hold no
secrets, logs, databases or private photos.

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

Not yet verified: the interactive installer UI.

Releases ship without code signing (owner decision, 2026-12-17): artifacts
are labeled `unsigned`, and signatures are never faked. Integrity rests on
HTTPS and the published SHA-256 checksums.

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
