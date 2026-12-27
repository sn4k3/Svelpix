//! How several watched folders share the work: a folder inside another one
//! goes by its own settings, and no folder takes copies made for another.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::session::resolve_root;
use super::{DestinationError, WatchConfig, copy_destination, path_under};
use crate::settings::WatchedFolder;

/// What decides which images belong to one watched folder. While it stays
/// equal, a running monitor stays valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderScope {
    path: PathBuf,
    recursive: bool,
    initial_scan: bool,
    output_dir: Option<PathBuf>,
    /// The other enabled folders, and whether each comes earlier in the list.
    others: Vec<(PathBuf, bool)>,
    /// Output folders of the other entries, also of disabled ones.
    outputs: Vec<PathBuf>,
}

impl FolderScope {
    /// The scope of the enabled folder at `path`.
    pub fn new(folders: &[WatchedFolder], path: &Path) -> Option<Self> {
        let at = folders.iter().position(|f| f.enabled && f.path == path)?;
        let folder = &folders[at];
        let others = || folders.iter().enumerate().filter(move |(i, _)| *i != at);
        Some(Self {
            path: folder.path.clone(),
            recursive: folder.recursive,
            initial_scan: folder.initial_scan,
            output_dir: folder.output_dir.clone(),
            others: others()
                .filter(|(_, f)| f.enabled)
                .map(|(i, f)| (f.path.clone(), i < at))
                .collect(),
            outputs: others().filter_map(|(_, f)| f.output_dir.clone()).collect(),
        })
    }

    /// Without the entries that are elsewhere by name, so that changing them
    /// does not restart this folder's monitor. Links are not followed here:
    /// check inputs against the whole scope before using them.
    pub fn related(mut self) -> Self {
        let (path, output) = (&self.path, &self.output_dir);
        self.others.retain(|(other, _)| {
            path_under(other, path).is_some()
                || output
                    .as_ref()
                    .is_some_and(|output| path_under(other, output).is_some())
        });
        self.outputs
            .retain(|output| path_under(output, path).is_some());
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The resolved output folder and what to monitor.
    pub fn config(&self) -> Result<(PathBuf, WatchConfig), DestinationError> {
        let roots: Vec<_> = std::iter::once(&self.path)
            .chain(self.others.iter().map(|(path, _)| path))
            .cloned()
            .collect();
        let output = copy_destination(self.output_dir.as_deref(), &roots)?;
        let resolve = |path: &PathBuf| resolve_root(path).unwrap_or_else(|| path.clone());
        let own = resolve(&self.path);
        let sources: Vec<_> = roots.iter().map(resolve).collect();
        let mut exclude = vec![output.clone()];
        // An output that contains a watched folder is refused, not excluded.
        exclude.extend(self.outputs.iter().map(resolve).filter(|output| {
            sources
                .iter()
                .all(|source| path_under(source, output).is_none())
        }));
        // The first entry of the same folder keeps it.
        exclude.extend(self.others.iter().filter_map(|(path, earlier)| {
            let path = resolve(path);
            let nested = path_under(&path, &own)
                .is_some_and(|rest| *earlier || !rest.as_os_str().is_empty());
            nested.then_some(path)
        }));
        let config = WatchConfig {
            roots: vec![self.path.clone()],
            recursive: self.recursive,
            exclude,
            settle: Duration::from_secs(2),
            initial_scan: self.initial_scan,
        };
        Ok((output, config))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BatchRequest, DiscoveredFile, Settings};

    #[test]
    fn each_image_belongs_to_the_most_specific_enabled_folder() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("photos");
        let nested = root.join("web");
        let folder = |path: &Path, output: &str| {
            let output_dir = dir.path().join(output);
            std::fs::create_dir_all(path).expect("source");
            std::fs::create_dir_all(&output_dir).expect("output");
            WatchedFolder {
                output_dir: Some(output_dir),
                ..Settings::default().watched_folder(path.to_path_buf())
            }
        };
        // The nested folder writes inside the outer one.
        let mut folders = vec![folder(&root, "copies"), folder(&nested, "photos/small")];
        let photos = ["a.jpg", "web/b.jpg", "small/c.jpg"].map(|name| root.join(name));
        for photo in &photos {
            std::fs::write(photo, b"photo").expect("write");
        }
        let taken = |folders: &[WatchedFolder], path: &Path| {
            let scope = FolderScope::new(folders, path).expect("enabled");
            [scope.clone(), scope.related()].map(|scope| {
                let (_, config) = scope.config().expect("config");
                let mut request = BatchRequest {
                    files: photos
                        .iter()
                        .map(|path| DiscoveredFile {
                            path: crate::paths::resolve(path).expect("resolve"),
                            relative: "x.jpg".into(),
                        })
                        .collect(),
                    ..BatchRequest::default()
                };
                super::super::retain_watch_inputs(&mut request, &config);
                let names = request.files.iter().map(|f| f.path.file_name());
                names
                    .map(|name| name.expect("name").to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(taken(&folders, &root), [["a.jpg"], ["a.jpg"]]);
        assert_eq!(taken(&folders, &nested), [["b.jpg"], ["b.jpg"]]);

        // A disabled folder leaves its images to the outer one, not its copies.
        folders[1].enabled = false;
        assert!(FolderScope::new(&folders, &nested).is_none());
        assert_eq!(
            taken(&folders, &root),
            [["a.jpg", "b.jpg"], ["a.jpg", "b.jpg"]]
        );
    }

    #[test]
    fn only_related_changes_restart_a_folder() {
        let settings = Settings::default();
        let folder = |path: &str, output: &str| WatchedFolder {
            output_dir: Some(output.into()),
            ..settings.watched_folder(path.into())
        };
        let mut folders = vec![folder("a", "out"), folder("b", "out")];
        let scope = |folders: &[WatchedFolder]| {
            FolderScope::new(folders, Path::new("a"))
                .expect("enabled")
                .related()
        };
        let before = scope(&folders);
        folders[1].enabled = false;
        folders[0].profile = crate::request::ProfileChoice::Custom("Web".into());
        folders.push(folder("c", "elsewhere"));
        assert_eq!(scope(&folders), before);
        folders.push(folder("a/nested", "out"));
        assert_ne!(scope(&folders), before);
        // The output may not contain any watched folder.
        folders.push(folder("out/in", "elsewhere"));
        assert_ne!(scope(&folders), before);
    }
}
