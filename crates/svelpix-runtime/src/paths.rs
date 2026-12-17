//! Path normalization helpers.

use std::path::{Path, PathBuf};

/// Canonicalize a path and present it in ordinary form.
///
/// On Windows `std::fs::canonicalize` returns verbatim paths (`\\?\C:\...`).
/// Rust's standard library adds the verbatim prefix itself for long paths, so
/// the ordinary form is safe to use and much friendlier to display.
pub fn resolve(path: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(|p| simplify(&p))
}

/// Strip a Windows verbatim prefix when an equivalent ordinary path exists.
pub fn simplify(path: &Path) -> PathBuf {
    let Some(s) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        let b = rest.as_bytes();
        if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplifies_verbatim_forms() {
        assert_eq!(
            simplify(Path::new(r"\\?\C:\a\b.jpg")),
            PathBuf::from(r"C:\a\b.jpg")
        );
        assert_eq!(
            simplify(Path::new(r"\\?\UNC\srv\share\x")),
            PathBuf::from(r"\\srv\share\x")
        );
        assert_eq!(
            simplify(Path::new(r"\\?\GLOBALROOT\x")),
            PathBuf::from(r"\\?\GLOBALROOT\x")
        );
        assert_eq!(
            simplify(Path::new("relative/x")),
            PathBuf::from("relative/x")
        );
    }
}
