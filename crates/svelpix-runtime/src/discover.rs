//! Source discovery. Never follows symbolic links or junctions.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use walkdir::WalkDir;

/// Maximum recursion depth for directory discovery.
pub const MAX_DEPTH: usize = 64;

/// File extensions considered during folder discovery. Explicitly selected
/// files are always inspected regardless of extension; format detection is
/// by signature, the extension only limits folder noise.
pub const IMAGE_EXTENSION_GROUPS: &[(svelpix_core::ImageFormat, &[&str])] = {
    use svelpix_core::ImageFormat::*;
    &[
        (Jpeg, &["jpg", "jpeg", "jpe", "jfif"]),
        (Png, &["png", "apng"]),
        (Gif, &["gif"]),
        (Webp, &["webp"]),
        (Tiff, &["tif", "tiff", "dng"]),
        (Bmp, &["bmp", "dib"]),
        (Avif, &["avif"]),
        (Jxl, &["jxl"]),
        (Heif, &["heic", "heif"]),
        (Svg, &["svg", "svgz"]),
        (Ico, &["ico"]),
        (Tga, &["tga"]),
        (Qoi, &["qoi"]),
        (Pnm, &["ppm", "pgm", "pbm", "pnm", "pam"]),
        (Jp2, &["jp2", "j2k", "j2c", "jpc", "jpx"]),
    ]
};

/// A discovered source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredFile {
    pub path: PathBuf,
    /// Output-relative path: `<root folder name>/<relative path>` for folder
    /// roots, `<file name>` for file roots. Contains only normal components.
    pub relative: PathBuf,
}

/// A discovery event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Discovery {
    File(DiscoveredFile),
    /// Symbolic link, junction or other reparse point that was not followed.
    LinkSkipped(PathBuf),
    /// Path that could not be read.
    Unreadable(PathBuf, String),
}

/// User exclusions applied to discovered files: glob patterns and size
/// limits. A pattern without `/` matches the file name; with `/` it matches
/// the output-relative path (`<root folder>/<sub>/<name>`, `/` separators).
/// `*` matches within one path component, `**` across components, `?` one
/// character. Matching ignores ASCII case.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DiscoveryFilter {
    pub exclude: Vec<String>,
    /// Skip files smaller than this many bytes (0 = no limit).
    pub min_bytes: u64,
    /// Skip files larger than this many bytes (0 = no limit).
    pub max_bytes: u64,
}

/// Longest accepted exclusion pattern.
pub const MAX_PATTERN_CHARS: usize = 256;

impl DiscoveryFilter {
    /// Whether every pattern is acceptable (non-empty, bounded length).
    pub fn is_valid(&self) -> bool {
        self.exclude
            .iter()
            .all(|p| !p.trim().is_empty() && p.chars().count() <= MAX_PATTERN_CHARS)
    }

    /// True if `file` passes the filter.
    pub fn accepts(&self, file: &DiscoveredFile) -> bool {
        if self.min_bytes > 0 || self.max_bytes > 0 {
            let len = std::fs::symlink_metadata(&file.path).map_or(0, |m| m.len());
            if (self.min_bytes > 0 && len < self.min_bytes)
                || (self.max_bytes > 0 && len > self.max_bytes)
            {
                return false;
            }
        }
        if self.exclude.is_empty() {
            return true;
        }
        let name = file
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let rel = file
            .relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join("/");
        !self.exclude.iter().any(|p| {
            let p = p.trim().replace('\\', "/").to_ascii_lowercase();
            if p.contains('/') {
                glob_match(p.trim_start_matches('/').as_bytes(), rel.as_bytes())
                    || glob_match(format!("**/{p}").as_bytes(), rel.as_bytes())
            } else {
                glob_match(p.as_bytes(), name.as_bytes())
            }
        })
    }
}

/// Iterative glob matcher (`*`, `**`, `?`) with bounded backtracking.
fn glob_match(pattern: &[u8], text: &[u8]) -> bool {
    fn rec(p: &[u8], t: &[u8], budget: &mut u32) -> bool {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        match p.first() {
            None => t.is_empty(),
            Some(b'*') if p.get(1) == Some(&b'*') => {
                let rest = p[2..].strip_prefix(b"/").unwrap_or(&p[2..]);
                (0..=t.len()).any(|i| rec(rest, &t[i..], budget))
            }
            Some(b'*') => {
                for i in 0..=t.len() {
                    if rec(&p[1..], &t[i..], budget) {
                        return true;
                    }
                    if t.get(i) == Some(&b'/') {
                        break;
                    }
                }
                false
            }
            Some(b'?') => {
                // One whole character: the lead byte and its UTF-8 continuation bytes.
                t.first().is_some_and(|&c| c != b'/') && {
                    let len = 1 + t[1..].iter().take_while(|&&c| c & 0xC0 == 0x80).count();
                    rec(&p[1..], &t[len..], budget)
                }
            }
            Some(&c) => t.first() == Some(&c) && rec(&p[1..], &t[1..], budget),
        }
    }
    let mut budget = 100_000;
    rec(pattern, text, &mut budget)
}

/// Output-relative path of `path` under the folder `root`
/// (`<root folder name>/<relative path>`), or `None` if it is not inside it
/// (or, when not `recursive`, not directly inside it).
pub fn relative_to_root(root: &Path, path: &Path, recursive: bool) -> Option<PathBuf> {
    let rel = path.strip_prefix(root).ok()?;
    if !recursive && rel.components().count() != 1 {
        return None;
    }
    let relative = PathBuf::from(root.file_name()?).join(rel);
    is_safe_relative(&relative).then_some(relative)
}

pub fn has_image_extension(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        IMAGE_EXTENSION_GROUPS
            .iter()
            .any(|(_, extensions)| extensions.iter().any(|x| x.eq_ignore_ascii_case(e)))
    })
}

/// True if `rel` consists only of normal path components.
pub fn is_safe_relative(rel: &Path) -> bool {
    rel.components().next().is_some() && rel.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Enumerate sources under `roots`, calling `emit` for each event.
/// Paths under any `exclude` directory (e.g. the output folder) are skipped.
/// A file reached through several roots is reported once, for the first one.
/// Returns early when `emit` returns `false` (cancellation/backpressure).
pub fn discover(
    roots: &[PathBuf],
    recursive: bool,
    exclude: &[PathBuf],
    mut emit: impl FnMut(Discovery) -> bool,
) {
    // One root cannot reach a file twice: links are not followed.
    let several = roots.len() > 1;
    let mut seen = HashSet::new();
    let mut emit = |event: Discovery| match &event {
        Discovery::File(file) if several && !seen.insert(file.path.clone()) => true,
        _ => emit(event),
    };
    for root in roots {
        let meta = match std::fs::symlink_metadata(root) {
            Ok(m) => m,
            Err(e) => {
                if !emit(Discovery::Unreadable(root.clone(), e.to_string())) {
                    return;
                }
                continue;
            }
        };
        if meta.file_type().is_symlink() {
            if !emit(Discovery::LinkSkipped(root.clone())) {
                return;
            }
            continue;
        }
        if meta.is_file() {
            let Some(name) = root.file_name() else {
                continue;
            };
            let event = Discovery::File(DiscoveredFile {
                path: root.clone(),
                relative: PathBuf::from(name),
            });
            if !emit(event) {
                return;
            }
            continue;
        }
        let root_name = root.file_name().map(PathBuf::from).unwrap_or_default();
        let walker = WalkDir::new(root)
            .follow_links(false)
            .follow_root_links(false)
            .max_depth(if recursive { MAX_DEPTH } else { 1 })
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| !exclude.iter().any(|x| e.path().starts_with(x)));
        for entry in walker {
            let event = match entry {
                Err(e) => Discovery::Unreadable(
                    e.path()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| root.clone()),
                    e.to_string(),
                ),
                Ok(e) if e.path_is_symlink() => Discovery::LinkSkipped(e.into_path()),
                Ok(e) if e.file_type().is_file() && has_image_extension(e.path()) => {
                    let Ok(rel) = e.path().strip_prefix(root) else {
                        continue;
                    };
                    let relative = root_name.join(rel);
                    if !is_safe_relative(&relative) {
                        continue;
                    }
                    Discovery::File(DiscoveredFile {
                        path: e.into_path(),
                        relative,
                    })
                }
                Ok(_) => continue,
            };
            if !emit(event) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_picker_and_discovery_cover_the_same_extensions() {
        let mut extensions = IMAGE_EXTENSION_GROUPS
            .iter()
            .flat_map(|(_, extensions)| extensions.iter().copied())
            .collect::<Vec<_>>();
        extensions.sort_unstable();
        assert_eq!(
            extensions,
            [
                "apng", "avif", "bmp", "dib", "dng", "gif", "heic", "heif", "ico", "j2c", "j2k",
                "jfif", "jp2", "jpc", "jpe", "jpeg", "jpg", "jpx", "jxl", "pam", "pbm", "pgm",
                "png", "pnm", "ppm", "qoi", "svg", "svgz", "tga", "tif", "tiff", "webp",
            ]
        );
        for extension in extensions {
            assert!(has_image_extension(Path::new(&format!(
                "image.{}",
                extension.to_uppercase()
            ))));
        }
        assert!(!has_image_extension(Path::new("notes.txt")));
    }

    #[test]
    fn discovers_nested_and_excludes_output() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("Trip");
        std::fs::create_dir_all(root.join("day1/ünï")).expect("mkdir");
        std::fs::create_dir_all(root.join("Optimized")).expect("mkdir");
        std::fs::write(root.join("a.JPG"), b"x").expect("w");
        std::fs::write(root.join("day1/ünï/b.jpeg"), b"x").expect("w");
        std::fs::write(root.join("notes.txt"), b"x").expect("w");
        std::fs::write(root.join("Optimized/c.jpg"), b"x").expect("w");

        let mut found = Vec::new();
        discover(
            std::slice::from_ref(&root),
            true,
            &[root.join("Optimized")],
            |d| {
                if let Discovery::File(f) = d {
                    found.push(f.relative);
                }
                true
            },
        );
        found.sort();
        assert_eq!(
            found,
            vec![
                PathBuf::from("Trip/a.JPG"),
                PathBuf::from("Trip/day1/ünï/b.jpeg")
            ]
        );

        let mut shallow = 0;
        discover(&[root], false, &[], |d| {
            shallow += usize::from(matches!(d, Discovery::File(_)));
            true
        });
        assert_eq!(shallow, 1);
    }

    #[test]
    fn overlapping_roots_report_a_file_once() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("Trip");
        std::fs::create_dir(&root).expect("mkdir");
        let (a, b) = (root.join("a.jpg"), root.join("b.jpg"));
        std::fs::write(&a, b"x").expect("w");
        std::fs::write(&b, b"x").expect("w");
        let mut found = Vec::new();
        discover(
            &[b.clone(), root.clone(), root, b.clone()],
            true,
            &[],
            |d| {
                if let Discovery::File(f) = d {
                    found.push(f.path);
                }
                true
            },
        );
        assert_eq!(found, [b, a]);
    }

    #[test]
    fn exclusion_patterns_match_names_and_paths() {
        let file = |p: &str| DiscoveredFile {
            path: PathBuf::from(format!("C:/x/{p}")),
            relative: PathBuf::from(p),
        };
        let f = DiscoveryFilter {
            exclude: vec![
                "*.tmp.jpg".into(),
                "Trip/raw/**".into(),
                "IMG_00?.JPG".into(),
            ],
            ..Default::default()
        };
        assert!(!f.accepts(&file("Trip/a.tmp.jpg")));
        assert!(!f.accepts(&file("Trip/raw/day1/b.jpg")));
        assert!(!f.accepts(&file("Trip/img_001.jpg")));
        assert!(f.accepts(&file("Trip/img_0012.jpg")));
        assert!(f.accepts(&file("Trip/cooked/b.jpg")));
        assert!(glob_match(b"a*c", b"abbbc"));
        assert!(!glob_match(b"a*c", b"ab/c"));
        assert!(glob_match(b"**/c", b"a/b/c"));
        // `?` is one character, not one UTF-8 byte.
        for name in ["photo-a.png", "photo-é.png", "photo-日.png", "photo-😀.png"] {
            assert!(glob_match(b"photo-?.png", name.as_bytes()), "{name}");
            assert!(!glob_match(b"photo-??.png", name.as_bytes()), "{name}");
        }
        assert!(glob_match(b"*?.png", "é.png".as_bytes()));
        assert!(!glob_match(b"a?b", b"a/b"));
        // Pathological patterns stay bounded.
        let p = "*a".repeat(40) + "b";
        assert!(!glob_match(p.as_bytes(), "a".repeat(60).as_bytes()));
        assert!(f.is_valid());
        assert!(
            !DiscoveryFilter {
                exclude: vec![" ".into()],
                ..Default::default()
            }
            .is_valid()
        );
    }

    #[test]
    fn rejects_unsafe_relative_paths() {
        assert!(is_safe_relative(Path::new("a/b.jpg")));
        assert!(!is_safe_relative(Path::new("../b.jpg")));
        assert!(!is_safe_relative(Path::new("")));
    }
}
