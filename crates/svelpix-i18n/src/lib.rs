//! Localization for Svelpix: embedded Fluent catalogs, BCP 47 negotiation
//! against the OS's ordered UI language preferences, and minimal number and
//! byte formatting. Has no GUI dependency.
//!
//! The product name is passed in as the `$app` variable on every message; it
//! is never written literally in catalogs.

mod format;
mod negotiate;
mod pseudo;

use std::collections::HashSet;
use std::sync::Mutex;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

pub use format::{format_bytes, format_percent};
pub use negotiate::{negotiate, system_preferences};

/// Canonical source locale.
pub const SOURCE_LOCALE: &str = "en";

/// Developer pseudo-locale (accented, ~40% longer, bracketed English). It is
/// never chosen by negotiation or listed in the UI; select it explicitly
/// (`--language en-XA` or `language = "en-XA"` in settings) to spot
/// hard-coded strings, truncation and layout problems.
pub const PSEUDO_LOCALE: &str = "en-XA";

/// Resolve an explicit user choice: the pseudo-locale is honored as-is,
/// anything else is negotiated against `supported`.
pub fn resolve_explicit<'a>(tag: &str, supported: &[&'a str]) -> &'a str {
    if tag.eq_ignore_ascii_case(PSEUDO_LOCALE) {
        PSEUDO_LOCALE
    } else {
        negotiate(&[tag.to_owned()], supported)
    }
}

/// A shipped locale with its native display name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocaleInfo {
    pub tag: &'static str,
    pub native_name: &'static str,
}

/// Locales with complete catalogs shipped in this build.
pub const SHIPPED_LOCALES: &[LocaleInfo] = &[
    LocaleInfo {
        tag: "en",
        native_name: "English",
    },
    LocaleInfo {
        tag: "pt-PT",
        native_name: "Português (Portugal)",
    },
    LocaleInfo {
        tag: "es",
        native_name: "Español",
    },
    LocaleInfo {
        tag: "fr",
        native_name: "Français",
    },
    LocaleInfo {
        tag: "de",
        native_name: "Deutsch",
    },
    LocaleInfo {
        tag: "it",
        native_name: "Italiano",
    },
    LocaleInfo {
        tag: "nl",
        native_name: "Nederlands",
    },
    LocaleInfo {
        tag: "zh-Hans",
        native_name: "简体中文",
    },
    LocaleInfo {
        tag: "zh-Hant",
        native_name: "繁體中文",
    },
    LocaleInfo {
        tag: "ja",
        native_name: "日本語",
    },
    LocaleInfo {
        tag: "ko",
        native_name: "한국어",
    },
    LocaleInfo {
        tag: "pt-BR",
        native_name: "Português (Brasil)",
    },
];

const DOMAINS: &[&str] = &["app", "queue", "settings", "errors", "cli", "inspect"];

macro_rules! catalog {
    ($loc:literal) => {
        &[
            include_str!(concat!("../locales/", $loc, "/app.ftl")),
            include_str!(concat!("../locales/", $loc, "/queue.ftl")),
            include_str!(concat!("../locales/", $loc, "/settings.ftl")),
            include_str!(concat!("../locales/", $loc, "/errors.ftl")),
            include_str!(concat!("../locales/", $loc, "/cli.ftl")),
            include_str!(concat!("../locales/", $loc, "/inspect.ftl")),
        ]
    };
}

/// Embedded catalog sources for a shipped locale, one per domain.
pub fn catalog_sources(tag: &str) -> Option<&'static [&'static str]> {
    match tag {
        "en" => Some(catalog!("en")),
        "pt-PT" => Some(catalog!("pt-PT")),
        "es" => Some(catalog!("es")),
        "fr" => Some(catalog!("fr")),
        "de" => Some(catalog!("de")),
        "it" => Some(catalog!("it")),
        "nl" => Some(catalog!("nl")),
        "zh-Hans" => Some(catalog!("zh-Hans")),
        "zh-Hant" => Some(catalog!("zh-Hant")),
        "ja" => Some(catalog!("ja")),
        "ko" => Some(catalog!("ko")),
        "pt-BR" => Some(catalog!("pt-BR")),
        _ => None,
    }
}

/// Domain names in the same order as [`catalog_sources`].
pub fn catalog_domains() -> &'static [&'static str] {
    DOMAINS
}

/// A message argument.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Str(String),
    Num(f64),
}

impl From<&str> for Arg {
    fn from(s: &str) -> Self {
        Self::Str(s.to_owned())
    }
}
impl From<String> for Arg {
    fn from(s: String) -> Self {
        Self::Str(s)
    }
}
impl From<u64> for Arg {
    fn from(n: u64) -> Self {
        Self::Num(n as f64)
    }
}
impl From<usize> for Arg {
    fn from(n: usize) -> Self {
        Self::Num(n as f64)
    }
}

type Bundle = FluentBundle<FluentResource>;

fn build_bundle(tag: &str) -> Bundle {
    let langid: LanguageIdentifier = tag.parse().unwrap_or_default();
    let mut bundle = Bundle::new_concurrent(vec![langid]);
    // Unicode isolation marks render as visible glyphs in many terminals and
    // in GPUI text; RTL locales are not shipped yet (docs/LOCALIZATION.md).
    bundle.set_use_isolating(false);
    for src in catalog_sources(tag).unwrap_or(catalog!("en")) {
        match FluentResource::try_new((*src).to_owned()) {
            Ok(res) => {
                // Duplicate ids are caught by tests; keep the first definition.
                let _ = bundle.add_resource(res);
            }
            Err((res, _)) => {
                let _ = bundle.add_resource(res);
            }
        }
    }
    bundle
}

/// Typed localization service for one resolved locale with English fallback.
pub struct Localizer {
    locale: &'static str,
    bundle: Bundle,
    fallback: Option<Bundle>,
    pseudo: bool,
    app_name: String,
    missing: Mutex<HashSet<String>>,
}

impl std::fmt::Debug for Localizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Localizer")
            .field("locale", &self.locale)
            .finish()
    }
}

impl Localizer {
    /// Create a localizer for a shipped locale tag (falls back to English
    /// for unknown tags). `app_name` fills the `$app` placeholder.
    pub fn new(tag: &str, app_name: &str) -> Self {
        let pseudo = tag.eq_ignore_ascii_case(PSEUDO_LOCALE);
        let locale = if pseudo {
            PSEUDO_LOCALE
        } else {
            SHIPPED_LOCALES
                .iter()
                .find(|l| l.tag.eq_ignore_ascii_case(tag))
                .map_or(SOURCE_LOCALE, |l| l.tag)
        };
        let catalog = if pseudo { SOURCE_LOCALE } else { locale };
        Self {
            locale,
            bundle: build_bundle(catalog),
            fallback: (catalog != SOURCE_LOCALE).then(|| build_bundle(SOURCE_LOCALE)),
            pseudo,
            app_name: app_name.to_owned(),
            missing: Mutex::new(HashSet::new()),
        }
    }

    /// Resolved locale tag.
    pub fn locale(&self) -> &'static str {
        self.locale
    }

    /// Whether the English source catalog defines `key` (every shipped
    /// locale must then define it too; tests enforce parity).
    pub fn has_message(&self, key: &str) -> bool {
        self.fallback
            .as_ref()
            .unwrap_or(&self.bundle)
            .has_message(key)
    }

    /// Format a message without extra arguments.
    pub fn t(&self, key: &str) -> String {
        self.t_args(key, &[])
    }

    /// Format a message with named arguments.
    pub fn t_args(&self, key: &str, args: &[(&str, Arg)]) -> String {
        let mut fargs = FluentArgs::new();
        fargs.set("app", FluentValue::from(self.app_name.as_str()));
        for (name, value) in args {
            match value {
                Arg::Str(s) => fargs.set(*name, FluentValue::from(s.as_str())),
                Arg::Num(n) => fargs.set(*name, FluentValue::from(*n)),
            }
        }
        if let Some(s) = format_in(&self.bundle, key, &fargs) {
            return if self.pseudo {
                pseudo::transform(&s)
            } else {
                s
            };
        }
        self.log_missing(key);
        self.fallback
            .as_ref()
            .and_then(|b| format_in(b, key, &fargs))
            .unwrap_or_else(|| key.to_owned())
    }

    fn log_missing(&self, key: &str) {
        if let Ok(mut set) = self.missing.lock()
            && set.insert(key.to_owned())
        {
            eprintln!(
                "[i18n] missing key {key:?} in locale {}; using fallback",
                self.locale
            );
        }
    }

    /// Human-readable byte size in this locale (IEC units).
    pub fn bytes(&self, n: u64) -> String {
        format_bytes(n, self.locale)
    }

    /// Percentage (`ratio` 0.0–1.0) in this locale.
    pub fn percent(&self, ratio: f64) -> String {
        format_percent(ratio, self.locale)
    }

    /// Decimal number with `decimals` places in this locale.
    pub fn decimal(&self, value: f64, decimals: usize) -> String {
        format::fmt_decimal(value, decimals, self.locale)
    }
}

fn format_in(bundle: &Bundle, key: &str, args: &FluentArgs<'_>) -> Option<String> {
    let msg = bundle.get_message(key)?;
    let pattern = msg.value()?;
    let mut errors = Vec::new();
    let s = bundle.format_pattern(pattern, Some(args), &mut errors);
    errors.is_empty().then(|| s.into_owned())
}

#[cfg(test)]
mod tests;
