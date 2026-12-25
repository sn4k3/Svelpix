//! Embed the menu icons and the same version resource the executables carry.

include!("../windows_version_info.rs");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    {
        use image::{
            ExtendedColorType,
            codecs::ico::{IcoEncoder, IcoFrame},
        };
        use resvg::{tiny_skia, usvg};

        let out =
            std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
        let mut rc = version_info()?;
        // Resource ids: `Icon` in src/lib.rs.
        for (id, file) in [
            (1, "../svelpix-desktop/assets/symbol.svg"),
            (2, "assets/compress.svg"),
            (3, "assets/convert.svg"),
            // Lucide icons of the app's profile list.
            (4, "assets/frame.svg"),
            (5, "assets/star.svg"),
            (6, "assets/settings-2.svg"),
            (7, "assets/fold-vertical.svg"),
            (8, "assets/minimize.svg"),
            (9, "assets/scan-search.svg"),
            (10, "assets/share-2.svg"),
        ] {
            println!("cargo:rerun-if-changed={file}");
            let tree = usvg::Tree::from_data(
                &std::fs::read(file)?,
                &usvg::Options::default(),
                &usvg::Resolvers::default(),
            )?;
            let mut frames = Vec::new();
            // Small icon sizes from 100% to 300% scaling.
            for size in [16_u32, 20, 24, 28, 32, 40, 48] {
                let scale = size as f32 / tree.size().width();
                let mut pixels = tiny_skia::Pixmap::new(size, size).expect("fixed icon size");
                resvg::render(
                    &tree,
                    tiny_skia::Transform::from_scale(scale, scale),
                    &mut pixels.as_mut(),
                );
                frames.push(IcoFrame::with_encoded(
                    pixels.encode_png()?,
                    size,
                    size,
                    ExtendedColorType::Rgba8,
                )?);
            }
            let icon = out.join(format!("{id}.ico"));
            IcoEncoder::new(std::fs::File::create(&icon)?).encode_images(&frames)?;
            rc.push_str(&format!(
                "{id} ICON \"{}\"\n",
                icon.display().to_string().replace('\\', "/")
            ));
        }
        let path = out.join("shell.rc");
        std::fs::write(&path, rc)?;
        embed_resource::compile_for_everything(path, embed_resource::NONE).manifest_required()?;
        // "Export should be PRIVATE" concerns import libraries of COM DLLs;
        // nothing links this one that way.
        if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
            println!("cargo:rustc-cdylib-link-arg=/IGNORE:4104");
        }
    }
    Ok(())
}
