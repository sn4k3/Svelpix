# ADR 0005: Localization with Project Fluent

Status: Accepted (Gate A)

## Context

The app must ship English and European Portuguese from the first GUI, pick the
language from the OS, allow a live override, and keep machine contracts (reason
codes, JSON, MCP) independent of the language.

## Decision

- Catalogs are Fluent (`.ftl`) files compiled into the binary from
  `crates/svelpix-i18n/locales/<locale>/`, using `fluent-bundle` 0.16 with the
  concurrent memoizer and bidi isolation turned off (plain-text terminals).
- The product name reaches every message as the `$app` variable from the
  identity manifest. Catalogs never contain it literally (checked by
  `scripts/check-branding.ps1`).
- Language negotiation is our own small two-pass matcher over `unic-langid`.
  Pass 1 matches the exact region or a generic, region-less locale. Pass 2
  matches across regions (Portuguese: `pt-BR` maps to `pt-BR` if shipped, else
  `pt-PT`). It never crosses scripts, and the fallback is `en`. OS
  preferences come from `sys-locale`.
- Byte sizes use IEC units. Decimal separators and percent spacing follow the
  locale through a small built-in table; this is not ICU.

## Consequences

- A missing key falls back to English and is logged once, so a missing
  translation is visible without crashing.
- Number formatting covers the shipped locales only. ICU4X is the planned
  replacement before many more locales are added.
- A pseudo-locale and CJK layout tests are not implemented yet (Gate B).
