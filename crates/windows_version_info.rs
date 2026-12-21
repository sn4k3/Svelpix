// Shared by the svelpix-cli and svelpix-desktop build scripts through `include!`, so both
// executables carry the same Windows version resource.

/// A `[section]` string value from `branding.toml` (flat `key = "value"` lines).
#[cfg(windows)]
fn branding(section: &str, key: &str) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let path = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets it"),
    )
    .join("../../branding.toml");
    println!("cargo:rerun-if-changed={}", path.display());
    let mut current = String::new();
    for line in std::fs::read_to_string(path)?.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name.to_owned();
        } else if current == section
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            let v = v.trim();
            return Ok(v
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .map(str::to_owned));
        }
    }
    Ok(None)
}

/// Version resource: Windows shows the publisher and copyright from it in the
/// file properties and Task Manager.
#[cfg(windows)]
fn version_info() -> Result<String, Box<dyn std::error::Error>> {
    let quote = |s: &str| s.replace('"', "\"\"");
    let name = quote(&branding("identity", "display_name")?.unwrap_or_default());
    let version = std::env::var("CARGO_PKG_VERSION")?;
    let numbers: Vec<u16> = version
        .split(['.', '-', '+'])
        .take(3)
        .map(|n| n.parse().unwrap_or(0))
        .collect();
    let [major, minor, patch] = [0, 1, 2].map(|i| numbers.get(i).copied().unwrap_or(0));
    let mut values = vec![
        ("FileDescription", name.clone()),
        ("FileVersion", version.clone()),
        ("ProductName", name),
        ("ProductVersion", version),
    ];
    if let Some(publisher) = branding("distribution", "publisher")? {
        let publisher = quote(&publisher);
        values.push(("LegalCopyright", format!("Copyright (C) {publisher}")));
        values.push(("CompanyName", publisher));
    }
    let values: String = values
        .iter()
        .map(|(k, v)| format!("      VALUE \"{k}\", \"{v}\"\n"))
        .collect();
    Ok(format!(
        "1 VERSIONINFO\nFILEVERSION {major},{minor},{patch},0\nPRODUCTVERSION {major},{minor},{patch},0\n\
         BEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904B0\"\n    BEGIN\n{values}    END\n  END\n\
         BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x409, 1200\n  END\nEND\n"
    ))
}
