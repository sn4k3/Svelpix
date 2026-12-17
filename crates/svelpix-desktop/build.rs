//! Generate native window icons: the tiled app icon for Linux, and the bare symbol for the
//! Windows executable so it fills the taskbar slot like other Windows 11 icons.
use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=assets/logo.svg");
    println!("cargo:rerun-if-changed=assets/symbol.svg");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    about_metadata()?;
    let logo = usvg::Tree::from_data(
        include_bytes!("assets/logo.svg"),
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )?;
    let render = |tree: &usvg::Tree, size| {
        let scale = size as f32 / tree.size().width();
        let mut pixels = tiny_skia::Pixmap::new(size, size).expect("fixed icon dimensions");
        resvg::render(
            tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixels.as_mut(),
        );
        pixels.encode_png()
    };
    fs::write(out.join("logo.png"), render(&logo, 256)?)?;

    #[cfg(windows)]
    {
        use image::{
            ExtendedColorType,
            codecs::ico::{IcoEncoder, IcoFrame},
        };
        let symbol = usvg::Tree::from_data(
            include_bytes!("assets/symbol.svg"),
            &usvg::Options::default(),
            &usvg::Resolvers::default(),
        )?;
        let mut frames = Vec::new();
        for size in [16, 24, 32, 48, 64, 128, 256] {
            frames.push(IcoFrame::with_encoded(
                render(&symbol, size)?,
                size,
                size,
                ExtendedColorType::Rgba8,
            )?);
        }
        let icon = out.join("logo.ico");
        IcoEncoder::new(fs::File::create(&icon)?).encode_images(&frames)?;
        // GPUI's Windows backend loads the executable's icon resource 1.
        let rc = out.join("logo.rc");
        fs::write(
            &rc,
            format!(
                "1 ICON \"{}\"\n{}",
                icon.display().to_string().replace('\\', "/"),
                version_info()?
            ),
        )?;
        embed_resource::compile(rc, embed_resource::NONE).manifest_required()?;
    }
    Ok(())
}

/// Build facts shown in About: the target triple and the locked GPUI kit
/// version, read from the workspace lock file so they never drift.
/// A `[section]` string value from `branding.toml` (flat `key = "value"` lines).
#[cfg(windows)]
fn branding(section: &str, key: &str) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let path = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets it"))
        .join("../../branding.toml");
    println!("cargo:rerun-if-changed={}", path.display());
    let mut current = String::new();
    for line in fs::read_to_string(path)?.lines().map(str::trim) {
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
    let version = env::var("CARGO_PKG_VERSION")?;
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

fn about_metadata() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rustc-env=SVELPIX_TARGET={}", env::var("TARGET")?);
    let lock = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets it"))
        .join("../../Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock.display());
    let text = fs::read_to_string(&lock).unwrap_or_default();
    let mut lines = text.lines();
    let version = lines
        .by_ref()
        .find(|l| l.trim() == r#"name = "gpui-kit""#)
        .and_then(|_| lines.next())
        .and_then(|l| l.trim().strip_prefix("version = \""))
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or("unknown");
    println!("cargo:rustc-env=SVELPIX_GPUI_KIT_VERSION={version}");
    Ok(())
}
