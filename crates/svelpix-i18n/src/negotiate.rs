//! BCP 47 locale negotiation.
//!
//! Algorithm (documented in docs/LOCALIZATION.md):
//! 1. Normalize each preference; invalid tags are ignored. Chinese tags get
//!    an implied script (`zh-TW`/`zh-HK`/`zh-MO` → Hant, `zh`/`zh-CN`/`zh-SG`
//!    → Hans).
//! 2. Pass 1, in preference order: same language and script, and either the
//!    same region or a region-less ("generic") supported locale. An exact
//!    region match wins over a generic one. So `de-AT` → `de`, `en-GB` → `en`.
//! 3. Pass 2, in preference order: same language and script with a different
//!    region (cross-region fallback). Portuguese prefers `pt-BR` for Brazil
//!    and `pt-PT` for every other region. Chinese never crosses scripts.
//!    Pass 2 only runs if no preference matched in pass 1, so a user listing
//!    `pt-BR, en-US` gets English rather than a regional substitute while
//!    `pt-BR` is not shipped.
//! 4. Otherwise English.

use unic_langid::LanguageIdentifier;

use crate::SOURCE_LOCALE;

/// The OS's ordered UI language preferences (never keyboard, region or
/// number-format settings). Uses `GetUserPreferredUILanguages` on Windows,
/// `NSLocale.preferredLanguages` on macOS and `LANGUAGE`/`LC_*`/`LANG` on
/// Linux, via `sys-locale`.
pub fn system_preferences() -> Vec<String> {
    sys_locale::get_locales().collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tag {
    lang: String,
    script: Option<String>,
    region: Option<String>,
}

fn parse(tag: &str) -> Option<Tag> {
    // POSIX forms like `pt_PT.UTF-8@euro`.
    let cleaned = tag.split(['.', '@']).next()?.replace('_', "-");
    let id: LanguageIdentifier = cleaned.parse().ok()?;
    let lang = id.language.as_str().to_ascii_lowercase();
    if lang == "und" {
        return None;
    }
    let region = id.region.map(|r| r.as_str().to_ascii_uppercase());
    let mut script = id.script.map(|s| s.as_str().to_owned());
    if lang == "zh" && script.is_none() {
        script = Some(
            match region.as_deref() {
                Some("TW" | "HK" | "MO") => "Hant",
                _ => "Hans",
            }
            .to_owned(),
        );
    }
    Some(Tag {
        lang,
        script,
        region,
    })
}

/// Pick the best supported locale for the ordered `preferences`.
/// `supported` must contain [`SOURCE_LOCALE`].
pub fn negotiate<'a>(preferences: &[String], supported: &[&'a str]) -> &'a str {
    let parsed_supported: Vec<(&'a str, Tag)> = supported
        .iter()
        .filter_map(|s| parse(s).map(|t| (*s, t)))
        .collect();
    let prefs: Vec<Tag> = preferences.iter().filter_map(|p| parse(p)).collect();
    let fallback = supported
        .iter()
        .copied()
        .find(|s| *s == SOURCE_LOCALE)
        .unwrap_or(SOURCE_LOCALE);

    // Pass 1: exact region, or a generic (region-less) locale.
    for p in &prefs {
        let same_lang = |t: &Tag| t.lang == p.lang && t.script == p.script;
        if let Some((s, _)) = parsed_supported
            .iter()
            .find(|(_, t)| same_lang(t) && t.region.is_some() && t.region == p.region)
            .or_else(|| {
                parsed_supported
                    .iter()
                    .find(|(_, t)| same_lang(t) && t.region.is_none())
            })
        {
            return s;
        }
    }
    // Pass 2: cross-region fallback within the same language and script.
    for p in &prefs {
        let same: Vec<&(&'a str, Tag)> = parsed_supported
            .iter()
            .filter(|(_, t)| t.lang == p.lang && t.script == p.script)
            .collect();
        if same.is_empty() {
            continue;
        }
        if p.lang == "pt" {
            let want = if p.region.as_deref() == Some("BR") {
                "BR"
            } else {
                "PT"
            };
            if let Some((s, _)) = same.iter().find(|(_, t)| t.region.as_deref() == Some(want)) {
                return s;
            }
        }
        // Prefer the region-less entry, then the first listed.
        if let Some((s, _)) = same.iter().find(|(_, t)| t.region.is_none()) {
            return s;
        }
        return same[0].0;
    }
    fallback
}
