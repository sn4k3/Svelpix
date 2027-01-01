//! Icon assets: gpui-kit's default component icons plus the few Lucide icons
//! the app uses beyond them, instead of embedding the whole catalog.
use std::borrow::Cow;
use std::sync::Arc;

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::{AssetSource, Image, ImageFormat, Result, SharedString};

// `Symbol` icons the UI uses that the default component bundle lacks. Add a
// name here when the UI starts using a new one; `every_used_icon_loads` fails
// until it is listed.
icon_assets!(
    Extra,
    [
        ArrowRightLeft,
        Bot,
        Bug,
        Camera,
        ChartColumn,
        ChevronsLeftRight,
        CircleQuestionMark,
        Coffee,
        Download,
        FoldVertical,
        FolderOutput,
        FolderPlus,
        FolderSync,
        HandHeart,
        ImagePlus,
        Images,
        Lightbulb,
        List,
        MapPin,
        MessageCircleQuestionMark,
        Pencil,
        Pin,
        RefreshCw,
        Scaling,
        ScanSearch,
        Share2,
        PinOff,
        ShieldAlert,
        ShieldCheck,
        SlidersHorizontal,
        Sparkles,
        Square,
        SquareChevronDown,
        SquareSplitHorizontal,
        Trash,
        Trophy
    ]
);

/// The app symbol shown in the title bars.
pub fn logo() -> Arc<Image> {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../assets/symbol.svg").to_vec(),
    ))
}

/// The application's asset source: the selected extras, then the defaults.
#[derive(Debug, Clone, Copy)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Extra.load(path)? {
            Some(bytes) => Ok(Some(bytes)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(Extra.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::assets::AllAssets;
    use std::path::Path;

    fn sources(dir: &Path, out: &mut String) {
        for entry in std::fs::read_dir(dir).expect("source directory") {
            let path = entry.expect("directory entry").path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push_str(&std::fs::read_to_string(&path).expect("source file"));
            }
        }
    }

    /// `Symbol::ImagePlus` is stored as `icons/image-plus.svg`.
    fn icon_path(name: &str) -> String {
        let mut kebab = String::new();
        for (i, c) in name.chars().enumerate() {
            if (c.is_ascii_uppercase() || c.is_ascii_digit()) && i > 0 {
                kebab.push('-');
            }
            kebab.push(c.to_ascii_lowercase());
        }
        format!("icons/{kebab}.svg")
    }

    /// Every `Symbol::` icon named in the desktop sources must load from the
    /// registered source; a missing one would render as an empty box.
    #[test]
    fn every_used_icon_loads() {
        let mut text = String::new();
        sources(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut text,
        );
        let mut names: Vec<&str> = text
            .match_indices("Symbol::")
            .map(|(at, m)| {
                let rest = &text[at + m.len()..];
                let end = rest
                    .find(|c: char| !c.is_ascii_alphanumeric())
                    .unwrap_or(rest.len());
                &rest[..end]
            })
            .filter(|name| name.starts_with(|c: char| c.is_ascii_uppercase()))
            .collect();
        names.sort_unstable();
        names.dedup();
        assert!(!names.is_empty(), "no Symbol icons found in the sources");
        for name in names {
            let path = icon_path(name);
            assert!(
                AllAssets.load(&path).expect("catalog lookup").is_some(),
                "{name}: {path} is not in the Lucide catalog (check the name mapping)"
            );
            // `Assets` reports an unknown path as an error, not `None`.
            assert!(
                AppAssets.load(&path).ok().flatten().is_some(),
                "{name} is not embedded; add it to `Extra` in assets.rs"
            );
        }
    }
}
