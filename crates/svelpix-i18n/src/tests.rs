use std::collections::{BTreeMap, BTreeSet};

use super::*;

/// message id -> set of `$variables`, parsed line-wise from FTL source.
fn messages(src: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in src.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if !line.starts_with(char::is_whitespace) {
            let id = line.split('=').next().unwrap_or_default().trim().to_owned();
            assert!(
                out.insert(id.clone(), BTreeSet::new()).is_none(),
                "duplicate id {id}"
            );
            current = Some(id);
        }
        let Some(id) = &current else { continue };
        let vars = out.get_mut(id).expect("current");
        let mut rest = line;
        while let Some(i) = rest.find('$') {
            rest = &rest[i + 1..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            vars.insert(name);
        }
    }
    out
}

fn locale_messages(tag: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut all = BTreeMap::new();
    for src in catalog_sources(tag).expect("shipped") {
        for (k, v) in messages(src) {
            assert!(
                all.insert(k.clone(), v).is_none(),
                "{tag}: duplicate id {k} across domains"
            );
        }
    }
    all
}

#[test]
fn catalogs_parse_without_errors() {
    for l in SHIPPED_LOCALES {
        for (domain, src) in catalog_domains()
            .iter()
            .zip(catalog_sources(l.tag).expect("shipped").iter())
        {
            assert!(
                FluentResource::try_new((*src).to_owned()).is_ok(),
                "{}/{domain}.ftl has syntax errors",
                l.tag
            );
        }
    }
}

#[test]
fn shipped_catalogs_are_complete_and_variables_match() {
    let source = locale_messages(SOURCE_LOCALE);
    for l in SHIPPED_LOCALES.iter().filter(|l| l.tag != SOURCE_LOCALE) {
        let target = locale_messages(l.tag);
        let missing: Vec<_> = source.keys().filter(|k| !target.contains_key(*k)).collect();
        let obsolete: Vec<_> = target.keys().filter(|k| !source.contains_key(*k)).collect();
        assert!(missing.is_empty(), "{}: missing keys {missing:?}", l.tag);
        assert!(obsolete.is_empty(), "{}: obsolete keys {obsolete:?}", l.tag);
        for (k, vars) in &source {
            assert_eq!(vars, &target[k], "{}: variables differ for {k}", l.tag);
        }
    }
}

#[test]
fn every_message_formats_without_raw_keys() {
    for l in SHIPPED_LOCALES {
        let loc = Localizer::new(l.tag, "Synthetic App Name");
        for k in locale_messages(l.tag).keys() {
            let args = [
                ("count", Arg::Num(2.0)),
                ("processed", Arg::Num(1.0)),
                ("optimized", Arg::Num(1.0)),
                ("skipped", Arg::Num(0.0)),
                ("cancelled", Arg::Num(1.0)),
                ("failed", Arg::Num(0.0)),
                ("done", Arg::Num(1.0)),
                ("total", Arg::Num(2.0)),
                ("saved", Arg::from("1 KiB")),
                ("original", Arg::from("2 KiB")),
                ("rate", Arg::Num(12.0)),
                ("exported", Arg::Num(1.0)),
                ("output", Arg::from("C:\\out")),
                ("width", Arg::Num(1600.0)),
                ("height", Arg::Num(1200.0)),
                ("metric", Arg::from("butteraugli")),
                ("value", Arg::from("0.8")),
                ("format", Arg::from("avif")),
                ("before", Arg::from("2 KiB")),
                ("after", Arg::from("1 KiB")),
                ("percent", Arg::from("50%")),
                ("quality", Arg::Num(85.0)),
                ("score", Arg::Num(80.0)),
                ("min", Arg::Num(70.0)),
                ("low", Arg::Num(40.0)),
                ("high", Arg::Num(98.0)),
                ("sampling", Arg::from("4:2:0")),
                ("tables", Arg::from("Robidoux")),
                ("coding", Arg::from("Sequential JPEG")),
                ("region", Arg::Num(70.0)),
                ("kib", Arg::Num(4.0)),
                ("entries", Arg::Num(2.0)),
                ("size", Arg::from("1 KiB")),
                ("days", Arg::Num(30.0)),
                ("path", Arg::from("C:\\photos\\a.jpg")),
                ("name", Arg::from("a.jpg")),
                ("id", Arg::Num(7.0)),
                ("ids", Arg::from("3, 9")),
                ("error", Arg::from("x")),
                ("reason", Arg::from("x")),
                ("resolved", Arg::from("English")),
                ("version", Arg::from("0.1.0")),
                ("publisher", Arg::from("Example Publisher")),
                ("author", Arg::from("Example Author")),
                ("years", Arg::from("2026-2027")),
                ("detail", Arg::from("exit code 1")),
                ("url", Arg::from("https://example.invalid/r")),
                ("current", Arg::from("0.1.0")),
                ("px", Arg::Num(2560.0)),
                ("mp", Arg::Num(12.5)),
                ("ratio", Arg::from("4:5")),
                ("label", Arg::from("Quality")),
                ("section", Arg::from("Appearance")),
                ("state", Arg::from("Watching for images")),
                ("profile", Arg::from("Balanced")),
                ("direction", Arg::from("smaller")),
                ("change", Arg::from("10%")),
            ];
            let s = loc.t_args(k, &args);
            assert_ne!(&s, k, "{}: {k} not formatted", l.tag);
            // These explain name patterns, whose placeholders are shown as
            // typed. Each must list all of them, untranslated.
            let mut rest = s.clone();
            if k.starts_with("copy-name-hint")
                || (k.starts_with("cli-help-") && k.ends_with("-arg-name"))
            {
                for p in [
                    "name",
                    "phone_name",
                    "date",
                    "time",
                    "year",
                    "month",
                    "day",
                    "hour",
                    "minute",
                    "second",
                    "folder",
                    "score",
                    "original_format",
                    "camera",
                    "lens",
                    "iso",
                    "aperture",
                    "focal",
                    "width",
                    "height",
                    "size",
                    "profile",
                    "quality",
                    "format",
                ] {
                    let p = format!("{{{p}}}");
                    assert!(rest.contains(&p), "{}: {k} lacks {p}", l.tag);
                    rest = rest.replace(&p, "");
                }
            }
            assert!(
                !rest.contains('{'),
                "{}: {k} has unresolved placeable: {s}",
                l.tag
            );
        }
    }
}

#[test]
fn catalogs_never_hardcode_the_display_name() {
    for l in SHIPPED_LOCALES {
        for src in catalog_sources(l.tag).expect("shipped") {
            assert!(
                !src.contains("Svelpix"),
                "{}: literal product name in catalog",
                l.tag
            );
        }
    }
    let loc = Localizer::new("en", "Zephyrine");
    assert_eq!(loc.t("onboarding-title"), "Welcome to Zephyrine");
}

#[test]
fn plural_selection() {
    let en = Localizer::new("en", "X");
    assert_eq!(
        en.t_args("summary-files", &[("count", Arg::Num(1.0))]),
        "1 file"
    );
    assert_eq!(
        en.t_args("summary-files", &[("count", Arg::Num(3.0))]),
        "3 files"
    );
    let pt = Localizer::new("pt-PT", "X");
    assert_eq!(
        pt.t_args("summary-files", &[("count", Arg::Num(1.0))]),
        "1 ficheiro"
    );
    assert_eq!(
        pt.t_args("summary-files", &[("count", Arg::Num(0.0))]),
        "0 ficheiros"
    );
}

#[test]
fn missing_key_falls_back_to_english_then_key() {
    let pt = Localizer::new("pt-PT", "X");
    assert_eq!(pt.t("definitely-missing"), "definitely-missing");
    assert_eq!(Localizer::new("xx", "X").locale(), "en");
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_owned()).collect()
}

const ALL_V1: &[&str] = &[
    "en", "pt-PT", "pt-BR", "es", "fr", "de", "it", "nl", "ja", "ko", "zh-Hans", "zh-Hant",
];

#[test]
fn negotiation_exact_and_regional() {
    assert_eq!(negotiate(&s(&["pt-PT", "en-US"]), ALL_V1), "pt-PT");
    assert_eq!(negotiate(&s(&["pt-BR"]), ALL_V1), "pt-BR");
    assert_eq!(negotiate(&s(&["pt-AO"]), ALL_V1), "pt-PT");
    assert_eq!(negotiate(&s(&["pt"]), ALL_V1), "pt-PT");
    assert_eq!(negotiate(&s(&["en-GB"]), ALL_V1), "en");
    assert_eq!(negotiate(&s(&["de-AT", "fr"]), ALL_V1), "de");
    assert_eq!(negotiate(&s(&["pt_PT.UTF-8"]), ALL_V1), "pt-PT");
}

#[test]
fn negotiation_respects_preference_order_before_cross_region_fallback() {
    // Only en + pt-PT shipped: a pt-BR user who also lists English gets
    // pt-PT only if no exact match exists for any preference.
    let shipped = &["en", "pt-PT"];
    assert_eq!(negotiate(&s(&["pt-BR", "en-US"]), shipped), "en");
    assert_eq!(negotiate(&s(&["pt-BR"]), shipped), "pt-PT");
    assert_eq!(negotiate(&s(&["en-US", "pt-PT"]), shipped), "en");
}

#[test]
fn negotiation_chinese_scripts_never_cross() {
    assert_eq!(negotiate(&s(&["zh-TW"]), ALL_V1), "zh-Hant");
    assert_eq!(negotiate(&s(&["zh-HK"]), ALL_V1), "zh-Hant");
    assert_eq!(negotiate(&s(&["zh-CN"]), ALL_V1), "zh-Hans");
    assert_eq!(negotiate(&s(&["zh"]), ALL_V1), "zh-Hans");
    assert_eq!(negotiate(&s(&["zh-Hant-TW"]), ALL_V1), "zh-Hant");
    let only_hans = &["en", "zh-Hans"];
    assert_eq!(negotiate(&s(&["zh-TW"]), only_hans), "en");
}

#[test]
fn negotiation_invalid_and_unsupported_fall_back_to_english() {
    assert_eq!(negotiate(&s(&["!!", "", "sw-KE"]), ALL_V1), "en");
    assert_eq!(negotiate(&[], ALL_V1), "en");
    assert_eq!(negotiate(&s(&["sw", "ja-JP"]), ALL_V1), "ja");
}

#[test]
fn formatting() {
    assert_eq!(format_bytes(512, "en"), "512 B");
    assert_eq!(format_bytes(1536, "en"), "1.5 KiB");
    assert_eq!(format_bytes(1536, "pt-PT"), "1,5 KiB");
    assert_eq!(format_bytes(250 * 1024 * 1024, "en"), "250 MiB");
    assert_eq!(format_percent(0.1234, "en"), "12.3%");
    assert_eq!(format_percent(0.1234, "pt-PT"), "12,3\u{a0}%");
}

#[test]
fn pseudo_locale_transforms_every_message_and_keeps_values() {
    let en = Localizer::new("en", "Synthetic App Name");
    let pseudo = Localizer::new(PSEUDO_LOCALE, "Synthetic App Name");
    assert_eq!(pseudo.locale(), PSEUDO_LOCALE);
    for k in locale_messages(SOURCE_LOCALE).keys() {
        let args = [
            ("count", Arg::Num(3.0)),
            ("processed", Arg::Num(3.0)),
            ("optimized", Arg::Num(1.0)),
            ("skipped", Arg::Num(1.0)),
            ("cancelled", Arg::Num(3.0)),
            ("failed", Arg::Num(1.0)),
            ("done", Arg::Num(1.0)),
            ("total", Arg::Num(3.0)),
            ("saved", Arg::from("1 KiB")),
            ("original", Arg::from("3 KiB")),
            ("rate", Arg::Num(12.0)),
            ("exported", Arg::Num(1.0)),
            ("output", Arg::from("C:\\out")),
            ("width", Arg::Num(1600.0)),
            ("height", Arg::Num(1200.0)),
            ("metric", Arg::from("butteraugli")),
            ("value", Arg::from("0.8")),
            ("format", Arg::from("avif")),
            ("before", Arg::from("3 KiB")),
            ("after", Arg::from("1 KiB")),
            ("percent", Arg::from("33%")),
            ("quality", Arg::Num(85.0)),
            ("score", Arg::Num(80.0)),
            ("min", Arg::Num(70.0)),
            ("low", Arg::Num(40.0)),
            ("high", Arg::Num(98.0)),
            ("sampling", Arg::from("4:2:0")),
            ("tables", Arg::from("Robidoux")),
            ("coding", Arg::from("Sequential JPEG")),
            ("region", Arg::Num(70.0)),
            ("kib", Arg::Num(4.0)),
            ("entries", Arg::Num(3.0)),
            ("size", Arg::from("1 KiB")),
            ("days", Arg::Num(30.0)),
            ("path", Arg::from("C:\\photos\\a.jpg")),
            ("name", Arg::from("a.jpg")),
            ("id", Arg::Num(7.0)),
            ("ids", Arg::from("3, 9")),
            ("error", Arg::from("x")),
            ("reason", Arg::from("x")),
            ("resolved", Arg::from("English")),
            ("version", Arg::from("0.3.0")),
            ("publisher", Arg::from("Example Publisher")),
            ("author", Arg::from("Example Author")),
            ("years", Arg::from("2026-2027")),
            ("detail", Arg::from("exit code 1")),
            ("url", Arg::from("https://example.invalid/r")),
            ("current", Arg::from("0.1.0")),
            ("px", Arg::Num(2560.0)),
            ("mp", Arg::Num(12.5)),
            ("ratio", Arg::from("4:5")),
            ("label", Arg::from("Quality")),
            ("section", Arg::from("Appearance")),
            ("state", Arg::from("Watching for images")),
            ("profile", Arg::from("Balanced")),
            ("direction", Arg::from("smaller")),
            ("change", Arg::from("10%")),
        ];
        let plain = en.t_args(k, &args);
        let p = pseudo.t_args(k, &args);
        assert!(p.starts_with('[') && p.ends_with(']'), "{k}: {p}");
        assert!(
            p.chars().count() >= plain.chars().count() + 2,
            "{k}: not expanded"
        );
        // Digits from arguments survive the transform.
        if plain.contains('3') {
            assert!(p.contains('3'), "{k}: lost a numeric argument: {p}");
        }
    }
}

#[test]
fn explicit_choice_resolution() {
    let supported: Vec<&str> = SHIPPED_LOCALES.iter().map(|l| l.tag).collect();
    assert_eq!(resolve_explicit("en-XA", &supported), PSEUDO_LOCALE);
    assert_eq!(resolve_explicit("EN-xa", &supported), PSEUDO_LOCALE);
    assert_eq!(resolve_explicit("pt", &supported), "pt-PT");
    assert_eq!(resolve_explicit("pt-BR", &supported), "pt-BR");
    assert_eq!(resolve_explicit("zh-CN", &supported), "zh-Hans");
    assert_eq!(resolve_explicit("ja-JP", &supported), "ja");
    assert_eq!(resolve_explicit("xx-YY", &supported), "en");
    // Negotiation from OS preferences never yields the pseudo-locale.
    assert_eq!(negotiate(&["en-XA".into()], &supported), "en");
}
