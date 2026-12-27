//! Generate native window icons: the tiled app icon for Linux, and the bare symbol for the
//! Windows executable so it fills the taskbar slot like other Windows 11 icons, and for the
//! macOS (36 pixels) and Linux tray icons.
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
    let symbol = usvg::Tree::from_data(
        include_bytes!("assets/symbol.svg"),
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )?;
    for size in [22, 32, 36, 64] {
        fs::write(out.join(format!("tray-{size}.png")), render(&symbol, size)?)?;
    }

    #[cfg(windows)]
    {
        use image::{
            ExtendedColorType,
            codecs::ico::{IcoEncoder, IcoFrame},
        };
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

include!("../windows_version_info.rs");

/// Build facts shown in About: the target triple and the locked GPUI kit
/// version, read from the workspace lock file so they never drift.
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
