//! Watch folders: report new or changed photos once they stop changing.
//!
//! * File-system notifications (`notify`) only mark paths as pending; a path
//!   is reported after its size and modification time stayed the same for
//!   the settle time and it can be opened, so half-copied files are skipped.
//! * Temporary and incomplete names (`.part`, `.crdownload`, `~$…`, hidden
//!   files, this program's own temporary files) and links are ignored.
//! * Excluded directories (the output folder, the journal folder) are never
//!   reported, which prevents feedback loops.
//! * A path is reported again only when its size or modification time
//!   changed since it was last reported.
//!
//! Nothing here optimizes or writes: the caller runs the normal batch on
//! the reported files, with the same writer and policies.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use notify::{EventKind, RecursiveMode, Watcher};

use crate::discover::{DiscoveredFile, Discovery, discover, relative_to_root};

/// Watch settings.
#[derive(Debug, Clone)]
pub struct WatchConfig {
    pub roots: Vec<PathBuf>,
    pub recursive: bool,
    /// Directories whose contents are never reported.
    pub exclude: Vec<PathBuf>,
    /// How long a file must stay unchanged before it is reported.
    pub settle: Duration,
    /// Also report files that already exist when watching starts.
    pub initial_scan: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    #[error("cannot watch {0}: {1}")]
    Watch(PathBuf, String),
    #[error("{0} is not a folder")]
    NotAFolder(PathBuf),
}

fn is_temporary(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    let lower = name.to_ascii_lowercase();
    lower.starts_with('.')
        || lower.starts_with("~$")
        || [".part", ".crdownload", ".tmp", ".download", ".partial"]
            .iter()
            .any(|s| lower.ends_with(s))
}

type Signature = (u64, Option<SystemTime>);

struct Pending {
    signature: Signature,
    since: Instant,
    file: DiscoveredFile,
}

/// Watch until `stop` is set, calling `on_ready` with batches of settled
/// files (never empty). Blocks the calling thread.
pub fn watch(
    cfg: &WatchConfig,
    stop: &AtomicBool,
    mut on_ready: impl FnMut(Vec<DiscoveredFile>),
) -> Result<(), WatchError> {
    let roots: Vec<PathBuf> = cfg
        .roots
        .iter()
        .map(|r| crate::paths::resolve(r).unwrap_or_else(|_| r.clone()))
        .collect();
    for r in &roots {
        if !std::fs::symlink_metadata(r).is_ok_and(|m| m.is_dir()) {
            return Err(WatchError::NotAFolder(r.clone()));
        }
    }
    let (tx, rx) = mpsc::channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event
            && matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Any
            )
        {
            for p in event.paths {
                let _ = tx.send(p);
            }
        }
    })
    .map_err(|e| WatchError::Watch(PathBuf::new(), e.to_string()))?;
    let mode = if cfg.recursive {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    };
    for r in &roots {
        watcher
            .watch(r, mode)
            .map_err(|e| WatchError::Watch(r.clone(), e.to_string()))?;
    }

    let mut tracker = Tracker {
        roots: &roots,
        cfg,
        pending: HashMap::new(),
        reported: HashMap::new(),
    };
    if cfg.initial_scan {
        discover(&roots, cfg.recursive, &cfg.exclude, |d| {
            if let Discovery::File(f) = d {
                tracker.offer(f.path);
            }
            !stop.load(Ordering::Relaxed)
        });
    }
    while !stop.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(p) => {
                tracker.offer(p);
                while let Ok(p) = rx.try_recv() {
                    tracker.offer(p);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let ready = tracker.settled();
        if !ready.is_empty() {
            on_ready(ready);
        }
    }
    Ok(())
}

struct Tracker<'a> {
    roots: &'a [PathBuf],
    cfg: &'a WatchConfig,
    pending: HashMap<PathBuf, Pending>,
    reported: HashMap<PathBuf, Signature>,
}

fn signature(path: &Path) -> Option<Signature> {
    let m = std::fs::symlink_metadata(path).ok()?;
    (m.is_file() && !m.file_type().is_symlink()).then(|| (m.len(), m.modified().ok()))
}

impl Tracker<'_> {
    fn offer(&mut self, path: PathBuf) {
        if is_temporary(&path)
            || !crate::discover::has_image_extension(&path)
            || self.cfg.exclude.iter().any(|x| path.starts_with(x))
        {
            return;
        }
        let Some(file) = self.roots.iter().find_map(|root| {
            relative_to_root(root, &path, self.cfg.recursive).map(|relative| DiscoveredFile {
                path: path.clone(),
                relative,
            })
        }) else {
            return;
        };
        let Some(sig) = signature(&path) else {
            self.pending.remove(&path);
            return;
        };
        let entry = self.pending.entry(path).or_insert(Pending {
            signature: sig,
            since: Instant::now(),
            file,
        });
        if entry.signature != sig {
            entry.signature = sig;
            entry.since = Instant::now();
        }
    }

    fn settled(&mut self) -> Vec<DiscoveredFile> {
        let mut ready = Vec::new();
        let mut done = Vec::new();
        for (path, p) in &mut self.pending {
            match signature(path) {
                None => done.push(path.clone()),
                Some(sig) if sig != p.signature => {
                    p.signature = sig;
                    p.since = Instant::now();
                }
                Some(sig) if p.since.elapsed() >= self.cfg.settle => {
                    done.push(path.clone());
                    // Writers that hold the file open exclusively are not done.
                    if std::fs::File::open(path).is_err() {
                        continue;
                    }
                    if self.reported.get(path) != Some(&sig) {
                        self.reported.insert(path.clone(), sig);
                        ready.push(p.file.clone());
                    }
                }
                Some(_) => {}
            }
        }
        for p in done {
            self.pending.remove(&p);
        }
        ready.sort_by(|a, b| a.path.cmp(&b.path));
        ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_temporary_names() {
        assert!(is_temporary(Path::new("a/.svelpix-tmp-1.jpg")));
        assert!(is_temporary(Path::new("a/photo.jpg.part")));
        assert!(is_temporary(Path::new("a/~$photo.jpg")));
        assert!(!is_temporary(Path::new("a/photo.jpg")));
    }

    #[test]
    fn reports_settled_files_once_and_skips_excluded_folders() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("in");
        let out = root.join("out");
        std::fs::create_dir_all(&out).expect("mkdir");
        let cfg = WatchConfig {
            roots: vec![root.clone()],
            recursive: true,
            exclude: vec![crate::paths::resolve(&out).expect("out")],
            settle: Duration::from_millis(300),
            initial_scan: false,
        };
        let stop = AtomicBool::new(false);
        let seen = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|s| {
            s.spawn(|| {
                watch(&cfg, &stop, |files| {
                    seen.lock()
                        .expect("lock")
                        .extend(files.into_iter().map(|f| f.relative));
                })
                .expect("watch");
            });
            std::thread::sleep(Duration::from_millis(400));
            std::fs::write(root.join("a.jpg"), b"x").expect("w");
            std::fs::write(out.join("b.jpg"), b"x").expect("w");
            std::fs::write(root.join("c.jpg.part"), b"x").expect("w");
            std::thread::sleep(Duration::from_millis(1500));
            stop.store(true, Ordering::Relaxed);
        });
        let seen = seen.into_inner().expect("lock");
        assert_eq!(seen, vec![PathBuf::from("in/a.jpg")]);
    }
}
