//! Minimal locale-aware number formatting.
//!
//! Interim implementation covering the decimal separator and percent spacing
//! of the v1 locales. Full CLDR formatting (ICU4X) is a tracked follow-up in
//! docs/ROADMAP.md. Machine interfaces always emit raw integers instead.

fn decimal_comma(locale: &str) -> bool {
    let lang = locale.split('-').next().unwrap_or(locale);
    matches!(lang, "pt" | "es" | "fr" | "de" | "it" | "nl")
}

/// A decimal number with `decimals` places and the locale's separator.
pub fn fmt_decimal(value: f64, decimals: usize, locale: &str) -> String {
    let s = format!("{value:.decimals$}");
    if decimal_comma(locale) {
        s.replace('.', ",")
    } else {
        s
    }
}

/// Format a byte count with IEC units (KiB, MiB, GiB), shown explicitly.
pub fn format_bytes(n: u64, locale: &str) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let decimals = if value >= 100.0 { 0 } else { 1 };
    format!("{} {}", fmt_decimal(value, decimals, locale), UNITS[unit])
}

/// Format a ratio (0.0–1.0) as a percentage with one decimal.
pub fn format_percent(ratio: f64, locale: &str) -> String {
    let n = fmt_decimal(ratio * 100.0, 1, locale);
    let lang = locale.split('-').next().unwrap_or(locale);
    // CLDR uses a (no-break) space before % in these languages.
    if matches!(lang, "pt" | "fr" | "de" | "es") {
        format!("{n}\u{a0}%")
    } else {
        format!("{n}%")
    }
}
