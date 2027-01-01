//! Keeps the component list shown in About in step with what is built: every
//! version it names is the locked one, and every codec dependency is either
//! named or explicitly left out.

use svelpix_codecs::{
    DECODER_ID, ENCODER_ID, FORMAT_CODECS, METRIC_VERSION, SECONDARY_METRIC_VERSION, TRANSCODER_ID,
};

const LOCK: &str = include_str!("../../../Cargo.lock");
const MANIFEST: &str = include_str!("../Cargo.toml");

/// Native libraries built from source by a `-sys` crate, as (name, version,
/// crate, crate version). The crate does not carry the library's version, so
/// updating the crate means checking the bundled source again.
const NATIVE: &[(&str, &str, &str, &str)] = &[
    ("libjpeg-turbo", "3.1.0", "turbojpeg-sys", "1.2.0"),
    ("libjxl", "0.13.0", "jxl-codec-sys", "0.2.1"),
    ("libwebp", "1.3.1", "libwebp-sys", "0.9.6"),
];

/// Dependencies About does not name: our own crates, support code inside a
/// format that is already listed, and general helpers.
const NOT_LISTED: &[&str] = &[
    "svelpix-syscodec",
    "brotli-decompressor",
    "crc32fast",
    "gamut-color",
    "gamut-core",
    "jxl-bitstream",
    "jxl-oxide-common",
    "libwebp-sys",
    "rayon",
    "serde",
    "thiserror",
];

/// Every `(name, version)` About shows.
fn shown() -> Vec<(&'static str, &'static str)> {
    let texts = [
        DECODER_ID,
        ENCODER_ID,
        TRANSCODER_ID,
        METRIC_VERSION,
        SECONDARY_METRIC_VERSION,
    ]
    .into_iter()
    .chain(FORMAT_CODECS.iter().map(|&(_, codecs)| codecs));
    let mut found = Vec::new();
    for text in texts {
        let mut previous = "";
        for word in text.split([' ', '(', ')', '·', ',']) {
            if word.starts_with(|c: char| c.is_ascii_digit()) {
                // `ssimulacra2-rs` and `butteraugli-rs` are crate names with a suffix.
                found.push((previous.trim_end_matches("-rs"), word));
            }
            previous = word;
        }
    }
    found
}

fn locked(name: &str, version: &str) -> bool {
    let name = format!("name = \"{name}\"");
    let version = format!("version = \"{version}\"");
    let mut lines = LOCK.lines();
    while let Some(line) = lines.next() {
        if line == name && lines.next() == Some(version.as_str()) {
            return true;
        }
    }
    false
}

#[test]
fn listed_versions_are_the_locked_ones() {
    for (name, version) in shown() {
        match NATIVE.iter().find(|native| native.0 == name) {
            Some(&(_, expected, krate, locked_at)) => {
                assert_eq!(version, expected, "{name} version");
                assert!(
                    locked(krate, locked_at),
                    "{krate} moved: check which {name} it bundles, then update NATIVE and About"
                );
            }
            None => assert!(
                locked(name, version),
                "About shows {name} {version}, which Cargo.lock does not have"
            ),
        }
    }
}

#[test]
fn every_dependency_is_listed_or_left_out_on_purpose() {
    let shown = shown();
    let dependencies = MANIFEST
        .lines()
        .skip_while(|line| *line != "[dependencies]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split(['.', ' ', '=']).next())
        .filter(|name| !name.is_empty());
    let mut count = 0;
    for name in dependencies {
        count += 1;
        assert!(
            NOT_LISTED.contains(&name) || shown.iter().any(|&(listed, _)| listed == name),
            "add {name} to the About component list, or to NOT_LISTED with a reason"
        );
    }
    assert!(count > 20, "the manifest was not read");
}
