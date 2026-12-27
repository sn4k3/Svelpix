# Branding and identity

## Current status

| Field | Value |
| --- | --- |
| Display name | Svelpix |
| Slug | `svelpix` |
| Tagline | *Less size. Same brilliance.* (provisional, optional) |
| `provisional` | `false` |
| `public_name_cleared` | `true`: accepted by the owner (2026-12-17) |
| Repository URL | `https://github.com/sn4k3/Svelpix` (public since 2026-12-18) |
| Publisher / copyright holder | `PTRTECH` (`[distribution] publisher`) |
| App ID | `pt.ptrtech.svelpix` (`[distribution] app_id`): Linux desktop entry, icons and window class, macOS bundle identifier |
| MSI UpgradeCode | `6C30D598-761A-4B2A-8AA7-2599515DCD6C` (`[distribution] installer_upgrade_code`); permanent after 0.1.0, component GUIDs derive from it |
| Linux package maintainer | `author` and `maintainer_email` (`Tiago Conceição <tiago_caza@hotmail.com>`): DEB `Maintainer`, RPM `Packager`, Arch `packager`; RPM `Vendor` is the publisher |
| Homepage | The repository URL: DEB `Homepage`, RPM `URL`, Arch `url`, MSI Installed apps links, WinGet `PackageUrl` |

The owner has adopted Svelpix and accepted its clearance (2026-12-17).

## Single source of truth

`branding.toml` at the repository root is compiled into `svelpix-core`
(`svelpix_core::identity()`). These read from it:

- desktop window title;
- CLI `--version`, `--help` header and command name;
- MCP `serverInfo` (`name` = slug, `title` = display name);
- the `$app` variable in every localization message;
- the desktop Help menu links (`svelpix_core::identity::links()`), from
  `[distribution]`: `repository_url` (website, user guide, changelog,
  releases, issue forms, discussions, security advisories),
  `sponsor_github_url`, `sponsor_kofi_url` and `sponsor_paypal_url`. Only `https://` URLs are
  accepted; an unset link leaves its menu entry disabled.

Checks:

- `svelpix-core` unit test: a second synthetic display name ("Zephyrine")
  produces different titles and version lines from the same code, which shows
  that presentation does not hard-code the name.
- `svelpix-i18n` test and `scripts/check-branding.ps1` (run in CI): catalogs
  never contain the literal display name, message IDs never contain the slug,
  crate names start with the slug, and the CLI binary is named after the slug.

## Identifiers that do not change at runtime

These have to be migrated by hand if the slug changes:

| Identifier | Where |
| --- | --- |
| Cargo package and crate names `svelpix-*` / `svelpix_*` | `crates/*/Cargo.toml`, `use` statements, `Cargo.lock` |
| Executable names `svelpix`, `svelpix-desktop` | `crates/svelpix-cli/Cargo.toml` (`[[bin]]`), `svelpix-desktop` package name |
| Settings storage key `svelpix` | `svelpix_runtime::settings::STORAGE_KEY` → `%APPDATA%\svelpix\` |
| Settings folder override `SVELPIX_CONFIG_DIR` | `svelpix_runtime::settings::CONFIG_DIR_ENV` |
| Temporary file prefix `.svelpix-tmp-` | `svelpix_runtime::writer` |
| App ID `pt.ptrtech.svelpix` | `branding.toml` (do not change after a release) |

Deliberately **not** branded: reason codes, JSON field names, schema versions,
MCP tool names, translation keys, and the hash algorithm (BLAKE3). Storage
uses a schema version so a rename does not reset settings.

The desktop, CLI and MCP share one data folder, named after the storage key
(`svelpix`) unless `SVELPIX_CONFIG_DIR` overrides it. Data from the project's
earlier working name is no longer read.

## Rename checklist

1. Owner approves the final name. Update `display_name`, `tagline` and
   `product_label`; set `provisional = false`.
2. Complete clearance (trademark registers, existing projects, crates.io and
   other registries, domains, store IDs). Only then set
   `public_name_cleared = true`.
3. If the slug changes: rename the Cargo packages and directories, imports,
   binaries, `Cargo.lock`, CLI examples, CI paths and release filenames.
4. Settings migration: read the old `%APPDATA%\<old-slug>\settings.toml` when
   the new one is missing, and add a test. Never move or delete user photos.
5. MCP: update client snippets in README and docs/MCP.md. Existing client
   configurations that point to the old executable must be reconfigured by
   hand. Document this in the release notes.
6. OS integration (when it exists): app IDs, shell extensions, and installer
   upgrade/uninstall identity. The MSI UpgradeCode is
   `distribution.installer_upgrade_code` in `branding.toml` and the per-user
   install folder and `HKCU\Software\<slug>` key follow the slug. Keep the
   UpgradeCode stable across renames. Component GUIDs include the slug
   because their paths change.
7. Assets: icon and logo (final art only after owner approval), README,
   links.
8. Run `./scripts/check-branding.ps1 -RequirePublicRelease` and the full test
   suite.

## Public release gate

`.github/workflows/release.yml` runs
`scripts/check-branding.ps1 -RequirePublicRelease`, which fails while
`provisional = true` or `public_name_cleared = false`. Local builds, tests and
internal packaging are not blocked.
