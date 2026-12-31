//! The Linux and macOS packages offer every picture format the app opens in
//! "Open with". They read the list from `scripts/file-types.toml`.

use std::collections::BTreeSet;

use svelpix_runtime::discover::IMAGE_EXTENSION_GROUPS;

#[derive(serde::Deserialize)]
struct FileTypes {
    r#type: Vec<FileType>,
}

#[derive(serde::Deserialize)]
struct FileType {
    extensions: Vec<String>,
    mime: Vec<String>,
    #[serde(default)]
    utis: Vec<String>,
    declare: Option<String>,
}

#[test]
fn packages_offer_every_supported_format() {
    let types: FileTypes =
        toml::from_str(include_str!("../../../scripts/file-types.toml")).expect("file types");
    let mut listed = BTreeSet::new();
    for kind in &types.r#type {
        assert!(!kind.mime.is_empty(), "{:?}: no MIME type", kind.extensions);
        // Without a system identifier the type must be declared for macOS.
        assert!(
            !kind.utis.is_empty() || kind.declare.is_some(),
            "{:?}: no macOS type",
            kind.extensions
        );
        for extension in &kind.extensions {
            assert!(listed.insert(extension.as_str()), "{extension}: twice");
        }
    }
    let supported: BTreeSet<&str> = IMAGE_EXTENSION_GROUPS
        .iter()
        .flat_map(|(_, extensions)| extensions.iter().copied())
        .collect();
    assert_eq!(
        listed, supported,
        "scripts/file-types.toml (left) and IMAGE_EXTENSION_GROUPS (right) differ"
    );
}
