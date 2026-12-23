# Localization

The desktop and CLI ship English (`en`), Portuguese (`pt-PT`, `pt-BR`),
Spanish (`es`), French (`fr`), German (`de`), Italian (`it`), Dutch (`nl`),
Simplified Chinese (`zh-Hans`), Traditional Chinese (`zh-Hant`; `zh-TW`,
`zh-HK` and `zh-MO` resolve to it), Japanese (`ja`) and Korean (`ko`).
`nl`, `ko` and `zh-Hant` are machine-checked for key and variable parity
but have not been reviewed by native speakers.
Design: [ADR 0005](adr/0005-localization-fluent.md).

## How the language is chosen

1. If the user picked a language in Settings (or passed `--language` to the
   CLI), use it.
2. Otherwise (*System*), read the OS preferred languages in order and take the
   first that matches a shipped locale: the exact locale, or a region-less
   one (`pt-PT` matches `pt-PT`; `de-AT` would match `de`).
3. If nothing matched, try region fallbacks in preference order: Portuguese
   variants map to `pt-BR` if shipped, otherwise `pt-PT`. Scripts are never
   crossed (`zh-Hant` never becomes `zh-Hans`).
4. Fall back to English.

The Settings panel shows *System (resolved language)* so users can see what
System means on their machine. Changing the language updates every visible
string immediately and does not affect running batches, results or decisions.

## Catalogs

```text
crates/svelpix-i18n/locales/<locale>/
  app.ftl        main window, queue, notices
  queue.ftl      row states
  settings.ftl   settings panel
  errors.ftl     one message per reason code: reason-<code-in-kebab-case>
  cli.ftl        CLI human output
  inspect.ftl    Inspect window
```

Rules (enforced by tests in `crates/svelpix-i18n/src/tests.rs` and by
`scripts/check-branding.ps1`):

- Every key exists in every shipped locale, with the same variables.
- The product name is always `{ $app }`. It never appears as literal text, and
  keys never contain it.
- Use Fluent plural selectors for counts (`[one]` / `*[other]`).
- Tag, marker and codec names in the Inspect window (`FNumber`, `SOF2`,
  `4:2:0`) and the EXIF terms beside coded values are never translated.
- Reason codes, JSON fields, CLI flags and MCP tool names are never
  translated.

## Adding a language

1. Copy `locales/en/` to `locales/<bcp47-tag>/` and translate the values.
2. Register the locale and its native name in `SHIPPED_LOCALES` and in
   `catalog_sources` (`crates/svelpix-i18n/src/lib.rs`).
3. If the language uses a decimal comma or a space before `%`, add it to
   `format.rs`.
4. Run `cargo test -p svelpix-i18n`.
5. Have a native speaker review it before it ships. Mark incomplete
   translations as such in the pull request.

## Themes

*System* follows the OS light/dark setting at runtime. *Light* and *Dark*
override it and persist across restarts. Theme changes never alter image
pixels or results.

## Pseudo-locale (`en-XA`)

For developers and translators: `svelpix --language en-XA …`, or
`language = "en-XA"` in `settings.toml` for the desktop app, renders every
catalog message bracketed, accented and about 40% longer:

```text
  [Díméñsíöñs ~~~~]: 64 × 48 ([3 çömpöñéñts ~~~~], [básélíñé ~~~~])
```

Plain English text in pseudo mode means the string is hard-coded and not in a
catalog. A missing `]` means the text was truncated. The pseudo-locale is
never chosen automatically and is not listed in Settings. A test checks that
every message transforms and keeps its numeric arguments.

An explicit language choice (Settings or `--language`) is negotiated like the
OS preferences. `pt` resolves to Português (Portugal) and `pt-BR` to Português (Brasil).

## Not done yet

CJK layout was checked visually on 2026-12-14 (Windows 11, 1116×799):
the main window in `ja` and `zh-Hans`, the `ja` dark theme, the `ja`
Settings screen and a `zh-Hans` queue with long file names. Glyphs render,
nothing is clipped, long names end with an ellipsis. Not checked yet: the
preview and results screens in CJK, other sizes and display scaling, a
native-speaker review, any visual check of `ko` (Hangul) or `zh-Hant`, RTL layout and ICU-based number formatting (Gate B / D). In the CLI, `--help` descriptions and headings are localized
(`cli-help-*` messages), but clap's parse errors and syntax tokens such as
`[default: …]` are English only.
