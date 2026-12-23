//! Paste copied files and folders into the Optimize or the Convert list.
use super::*;
use gpui_kit::{ClipboardEntry, ClipboardItem};
use svelpix_runtime::discover::has_image_extension;

impl SvelpixApp {
    /// Adds the images and folders on the clipboard to the list on screen,
    /// as if they were dropped on it.
    pub(super) fn paste_files(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.keyboard_list() else {
            cx.propagate();
            return;
        };
        if let Some(item) = cx.read_from_clipboard() {
            self.add_to_list(list, clipboard_paths(&item), cx);
        }
    }
}

/// The paths a list takes from a drop or a paste: images and folders.
pub(super) fn importable(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths
        .iter()
        .filter(|path| has_image_extension(path) || path.is_dir())
        .cloned()
        .collect()
}

/// Copied files or, without any, the existing paths in the copied text. GPUI
/// reports files copied in a Linux file manager only as text, and Explorer's
/// "Copy as path" is text too.
fn clipboard_paths(item: &ClipboardItem) -> Vec<PathBuf> {
    let files = item
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths()),
            _ => None,
        })
        .flatten()
        .cloned()
        .collect::<Vec<_>>();
    if !files.is_empty() {
        return importable(&files);
    }
    let paths = item
        .text()
        .unwrap_or_default()
        .lines()
        .filter_map(text_path)
        .filter(|path| path.exists())
        .collect::<Vec<_>>();
    importable(&paths)
}

/// An absolute path, optionally in double quotes, or a `file://` URL.
fn text_path(line: &str) -> Option<PathBuf> {
    let line = line.trim();
    if line.starts_with("file://") {
        return url::Url::parse(line).ok()?.to_file_path().ok();
    }
    let path = line
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(line);
    Some(PathBuf::from(path)).filter(|path| path.is_absolute())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use gpui_kit::ExternalPaths;

    #[test]
    fn paste_takes_images_and_folders() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("a b.JPG");
        let folder = dir.path().join("trip");
        let other = dir.path().join("notes.txt");
        std::fs::write(&image, b"").unwrap();
        std::fs::write(&other, b"").unwrap();
        std::fs::create_dir(&folder).unwrap();
        let expected = vec![image.clone(), folder.clone()];

        // Copied files win over the text that comes with them.
        let files = ExternalPaths(
            [image.clone(), other.clone(), folder.clone()]
                .into_iter()
                .collect(),
        );
        let item = ClipboardItem {
            entries: vec![
                ClipboardEntry::String(gpui_kit::ClipboardString::new(
                    dir.path().display().to_string(),
                )),
                ClipboardEntry::ExternalPaths(files),
            ],
        };
        assert_eq!(clipboard_paths(&item), expected);

        let text = format!(
            "\"{}\"\r\n{}\n{}\n{}\nsome text\nrelative.jpg\n",
            image.display(),
            url::Url::from_file_path(&folder).unwrap(),
            other.display(),
            dir.path().join("missing.jpg").display(),
        );
        assert_eq!(clipboard_paths(&ClipboardItem::new_string(text)), expected);
    }
}
