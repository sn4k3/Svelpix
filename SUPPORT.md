# Getting help

Svelpix 0.1 is an early release, and support is best-effort.

## Before asking

1. Read the [User guide](docs/USER_GUIDE.md) and check
   [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md). Many "nothing happened"
   reports are intentional skips. Each skipped file shows a reason code, such as
   `INSUFFICIENT_SAVINGS` or `UNSUPPORTED_HDR_VARIANT`.
2. Run `svelpix inspect --json <file>` to see how Svelpix classified the file.
   In the desktop app, **Settings → About → Copy information** copies the
   version and system details to paste into a report.
3. Search existing issues.

## Troubleshooting

| Symptom | Likely cause |
| --- | --- |
| Every file is skipped with `INSUFFICIENT_SAVINGS` | The originals are already well compressed for the chosen profile. Try *Maximum compression*, or accept the skip. |
| `UNSUPPORTED_HDR_VARIANT` / `UNSUPPORTED_MOTION_PHOTO` | Only Ultra HDR (hdrgm 1.0 XMP and/or ISO 21496-1, gray or RGB gain map) and Motion Photo 1.0 files are optimized; other HDR and motion layouts are detected and left unchanged. The detail says what did not match. |
| The desktop app asks for an output folder | Copies are set to go to *A folder of your choice* and none is chosen yet. Choose one, or switch to *Same folder, with a suffix*. Originals are never overwritten unless you turn on *Replace originals*. |
| Build fails in `turbojpeg-sys` | CMake or NASM is missing from `PATH`; see [docs/BUILDING.md](docs/BUILDING.md). |
| Settings reset | The settings file could not be read, so defaults were used. A damaged file is kept as `settings.invalid.toml` in the same folder. |

## Where to ask

- **Bugs**: open an issue with the *Bug report* form.
- **HDR or Motion Photo device results**: use the *HDR / Motion Photo
  compatibility* form. Uploading images is never required.
- **Ideas**: use the *Feature request* form.
- **Security vulnerabilities**: do **not** open an issue. Follow
  [SECURITY.md](SECURITY.md).

A discussion forum or other support channel has not been set up yet. None is
listed here until the owner configures one.
