//! Watch folders: report new or changed photos once they stop changing.
//!
//! * File-system notifications mark paths as pending, discover newly arrived
//!   directories, or request a rescan after lost events. A file is reported
//!   once its signature has settled and it can be opened.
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
use std::fs::{File, Metadata, symlink_metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime};

use notify::event::{ModifyKind, RenameMode};
use notify::{EventKind, RecursiveMode, Watcher};
use walkdir::WalkDir;

use crate::discover::{DiscoveredFile, MAX_DEPTH, has_image_extension, is_safe_relative};

mod folders;
mod session;
pub use folders::{FolderScope, WatchOutput};
pub use session::{DestinationError, WatchSession, copy_destination, retain_watch_inputs};

const POLL_INTERVAL: Duration = Duration::from_millis(250);
const EVENT_QUEUE_CAPACITY: usize = 1024;
const ROOT_RETRY: Duration = Duration::from_millis(if cfg!(test) { 250 } else { 3000 });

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
}

struct PathEvent {
    paths: Vec<PathBuf>,
    scan_dirs: bool,
    removed: bool,
}

fn forward_event(
    event: notify::Result<notify::Event>,
    tx: &mpsc::SyncSender<PathEvent>,
    needs_rescan: &AtomicBool,
) {
    let event = match event {
        Ok(event) if !event.need_rescan() => event,
        _ => {
            // The backend may not know which paths were lost, even when it provides a hint.
            needs_rescan.store(true, Ordering::Relaxed);
            return;
        }
    };
    let scan_dirs = match event.kind {
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) | EventKind::Remove(_) => false,
        EventKind::Create(_) | EventKind::Any | EventKind::Modify(ModifyKind::Name(_)) => true,
        EventKind::Modify(_) => false,
        _ => return,
    };
    if matches!(
        tx.try_send(PathEvent {
            paths: event.paths,
            scan_dirs,
            removed: matches!(
                event.kind,
                EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(RenameMode::From))
            ),
        }),
        Err(mpsc::TrySendError::Full(_))
    ) {
        needs_rescan.store(true, Ordering::Relaxed);
    }
}

/// Watch until `stop` is set, calling `on_ready` with batches of settled
/// files (never empty). Blocks the calling thread.
pub fn watch(
    cfg: &WatchConfig,
    stop: &AtomicBool,
    mut on_ready: impl FnMut(Vec<DiscoveredFile>),
) -> Result<(), WatchError> {
    let mut roots = Vec::with_capacity(cfg.roots.len());
    for r in &cfg.roots {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        if !is_directory(r) {
            return Err(WatchError::NotAFolder(r.clone()));
        }
        roots.push(crate::paths::resolve(r).unwrap_or_else(|_| r.clone()));
    }

    let mut tracker = Tracker::new(&roots, cfg);
    if !cfg.initial_scan {
        tracker.scan_roots(true, stop);
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }

    let (tx, rx) = mpsc::sync_channel(EVENT_QUEUE_CAPACITY);
    let needs_rescan = Arc::new(AtomicBool::new(false));
    let callback_rescan = needs_rescan.clone();
    let mut watcher =
        notify::recommended_watcher(move |event| forward_event(event, &tx, &callback_rescan))
            .map_err(|e| WatchError::Watch(PathBuf::new(), e.to_string()))?;
    let mode = if cfg.recursive {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    };
    for r in &roots {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        watcher
            .watch(r, mode)
            .map_err(|e| WatchError::Watch(r.clone(), e.to_string()))?;
    }

    // Close the gap between taking the baseline and registering the last root.
    // Notifications that arrive during this pass stay queued.
    tracker.scan_roots(false, stop);
    let mut last_poll = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        if !apply_events(&mut tracker, &rx, last_poll, stop) {
            break;
        }
        if last_poll.elapsed() < POLL_INTERVAL {
            continue;
        }
        if needs_rescan.swap(false, Ordering::Relaxed) {
            tracker.scan_roots(false, stop);
        }
        last_poll = Instant::now();
        let ready = tracker.settled(last_poll, stop, |path| File::open(path).is_ok());
        if !ready.is_empty() && !stop.load(Ordering::Relaxed) {
            on_ready(ready);
        }
    }
    Ok(())
}

/// Like [watch], but retry unavailable roots and report changes in availability.
/// The availability vector follows the order of the configured roots. Without
/// `initial_scan`, files found the first time a root is available are its
/// baseline; later, only files that changed while it was away are reported.
pub fn watch_available(
    cfg: &WatchConfig,
    stop: &AtomicBool,
    mut on_availability: impl FnMut(Vec<bool>),
    mut on_ready: impl FnMut(Vec<DiscoveredFile>),
) -> Result<(), WatchError> {
    let (tx, rx) = mpsc::sync_channel(EVENT_QUEUE_CAPACITY);
    let needs_rescan = Arc::new(AtomicBool::new(false));
    let mut tracker = Tracker::new(&[], cfg);
    let mut watcher = None;
    let mut available = None;
    let mut resolved = Vec::new();
    let mut seen = Vec::<PathBuf>::new();
    let mut rebuild = false;
    let mut next_retry = Instant::now();
    let mut last_poll = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let rescan = needs_rescan.swap(false, Ordering::Relaxed);
        rebuild |= rescan || std::mem::take(&mut tracker.root_removed);
        if Instant::now() >= next_retry {
            let current: Vec<_> = cfg
                .roots
                .iter()
                .map(|root| {
                    if stop.load(Ordering::Relaxed) || !is_directory(root) {
                        return None;
                    }
                    let path = crate::paths::resolve(root).ok()?;
                    (!excluded(cfg, &path)).then_some(path)
                })
                .collect();
            if watcher.is_none()
                || current != resolved
                || rebuild
                || available.as_ref().is_some_and(|states: &Vec<bool>| {
                    states
                        .iter()
                        .zip(&current)
                        .any(|(active, path)| !active && path.is_some())
                })
            {
                let mut roots: Vec<_> = current.iter().flatten().cloned().collect();
                roots.sort_by(|a, b| {
                    a.components()
                        .count()
                        .cmp(&b.components().count())
                        .then_with(|| a.cmp(b))
                });
                roots.dedup();
                for root in &roots {
                    // Arrivals below a root that is already watched are new.
                    if !covers(&seen, root, cfg.recursive) {
                        if !cfg.initial_scan {
                            tracker.scan(root, max_depth(cfg), true, stop);
                        }
                        seen.push(root.clone());
                    }
                }
                let (tx, needs_rescan) = (tx.clone(), needs_rescan.clone());
                let mut replacement = notify::recommended_watcher(move |event| {
                    forward_event(event, &tx, &needs_rescan);
                })
                .map_err(|error| WatchError::Watch(PathBuf::new(), error.to_string()))?;
                let mode = if cfg.recursive {
                    RecursiveMode::Recursive
                } else {
                    RecursiveMode::NonRecursive
                };
                let mut registered = Vec::<PathBuf>::new();
                for root in &roots {
                    if stop.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    if !covers(&registered, root, cfg.recursive)
                        && replacement.watch(root, mode).is_ok()
                    {
                        registered.push(root.clone());
                    }
                }
                watcher = Some(replacement);
                let states: Vec<_> = current
                    .iter()
                    .map(|path| {
                        path.as_ref()
                            .is_some_and(|root| covers(&registered, root, cfg.recursive))
                    })
                    .collect();
                roots.retain(|root| covers(&registered, root, cfg.recursive));
                tracker.roots = roots;
                tracker.scan_roots(false, stop);
                if available.as_ref() != Some(&states) {
                    on_availability(states.clone());
                    available = Some(states);
                }
                resolved = current;
                rebuild = false;
            }
            next_retry = Instant::now() + ROOT_RETRY;
        }
        if rescan {
            tracker.scan_roots(false, stop);
        }
        if !apply_events(&mut tracker, &rx, last_poll, stop) {
            break;
        }
        if last_poll.elapsed() >= POLL_INTERVAL {
            last_poll = Instant::now();
            let ready = tracker.settled(last_poll, stop, |path| File::open(path).is_ok());
            if !ready.is_empty() && !stop.load(Ordering::Relaxed) {
                on_ready(ready);
            }
        }
    }
    Ok(())
}

fn covers(registered: &[PathBuf], root: &Path, recursive: bool) -> bool {
    registered.iter().any(|path| {
        path_under(root, path).is_some_and(|rest| recursive || rest.as_os_str().is_empty())
    })
}

fn apply_events(
    tracker: &mut Tracker<'_>,
    rx: &mpsc::Receiver<PathEvent>,
    last_poll: Instant,
    stop: &AtomicBool,
) -> bool {
    let timeout = POLL_INTERVAL.saturating_sub(last_poll.elapsed());
    let first = match rx.recv_timeout(timeout) {
        Ok(event) => Some(event),
        Err(mpsc::RecvTimeoutError::Timeout) => None,
        Err(mpsc::RecvTimeoutError::Disconnected) => return false,
    };
    for event in first
        .into_iter()
        .chain(rx.try_iter())
        .take(EVENT_QUEUE_CAPACITY)
    {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        tracker.apply(event, stop);
    }
    true
}

struct Tracker<'a> {
    roots: Vec<PathBuf>,
    cfg: &'a WatchConfig,
    pending: HashMap<PathBuf, Pending>,
    // One map holds the startup baseline and the last reported signatures.
    known: HashMap<PathBuf, Signature>,
    root_removed: bool,
}

fn is_directory(path: &Path) -> bool {
    symlink_metadata(path).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
}

fn signature(metadata: &Metadata) -> Option<Signature> {
    (metadata.is_file() && !metadata.file_type().is_symlink())
        .then(|| (metadata.len(), metadata.modified().ok()))
}

fn max_depth(cfg: &WatchConfig) -> usize {
    if cfg.recursive { MAX_DEPTH } else { 1 }
}

fn watch_root<'a>(
    roots: &'a [PathBuf],
    path: &Path,
    depth_limit: usize,
) -> Option<(&'a Path, usize)> {
    roots.iter().find_map(|root| {
        let relative = path_under(path, root)?;
        let depth = relative.components().count();
        (depth <= depth_limit && is_safe_relative(relative)).then_some((root.as_path(), depth))
    })
}

fn excluded(cfg: &WatchConfig, path: &Path) -> bool {
    cfg.exclude.iter().any(|x| path_under(path, x).is_some())
}

pub(crate) fn path_under<'a>(path: &'a Path, root: &Path) -> Option<&'a Path> {
    #[cfg(not(windows))]
    {
        path.strip_prefix(root).ok()
    }
    #[cfg(windows)]
    {
        let mut parts = path.components();
        for expected in root.components() {
            let actual = parts.next()?.as_os_str();
            let expected = expected.as_os_str();
            if !actual.eq_ignore_ascii_case(expected)
                && !actual
                    .to_str()
                    .zip(expected.to_str())
                    .is_some_and(|(a, b)| a.to_uppercase() == b.to_uppercase())
            {
                return None;
            }
        }
        Some(parts.as_path())
    }
}

fn allowed_ancestors(path: &Path, root: &Path) -> bool {
    is_directory(root)
        && path
            .ancestors()
            .skip(1)
            .take_while(|parent| path_under(parent, root).is_none_or(|p| !p.as_os_str().is_empty()))
            .all(|parent| !is_temporary(parent) && is_directory(parent))
}

impl<'a> Tracker<'a> {
    fn new(roots: &[PathBuf], cfg: &'a WatchConfig) -> Self {
        Self {
            roots: roots.to_vec(),
            cfg,
            pending: HashMap::new(),
            known: HashMap::new(),
            root_removed: false,
        }
    }

    fn apply(&mut self, event: PathEvent, stop: &AtomicBool) {
        let limit = max_depth(self.cfg);
        for mut path in event.paths {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if event.removed {
                // A root that disappears, such as an unplugged drive, may
                // return: keep what is known about its files.
                if self
                    .roots
                    .iter()
                    .any(|root| path_under(root, &path).is_some())
                {
                    self.root_removed = true;
                    continue;
                }
                if matches!(symlink_metadata(&path), Err(e) if e.kind() == ErrorKind::NotFound) {
                    if has_image_extension(&path) {
                        self.known.remove(&path);
                    } else {
                        self.known.retain(|p, _| path_under(p, &path).is_none());
                    }
                }
                continue;
            }
            let image = has_image_extension(&path);
            if (!image && !event.scan_dirs) || is_temporary(&path) || excluded(self.cfg, &path) {
                continue;
            }
            let Some((root, depth)) = watch_root(&self.roots, &path, limit) else {
                continue;
            };
            if !allowed_ancestors(&path, root) {
                continue;
            }
            let Ok(metadata) = symlink_metadata(&path) else {
                continue;
            };
            if image && let Some(sig) = signature(&metadata) {
                // Use the same on-disk spelling for Windows notifications and scans.
                if cfg!(windows) {
                    let Ok(resolved) = crate::paths::resolve(&path) else {
                        continue;
                    };
                    path = resolved;
                }
                if !excluded(self.cfg, &path) {
                    self.offer(path, sig);
                }
            } else if event.scan_dirs && depth < limit && metadata.is_dir() {
                self.scan(&path, limit - depth, false, stop);
            }
        }
    }

    fn scan_roots(&mut self, baseline: bool, stop: &AtomicBool) {
        if !baseline {
            self.known.retain(|path, _| {
                stop.load(Ordering::Relaxed)
                    || !matches!(symlink_metadata(path), Err(e) if e.kind() == ErrorKind::NotFound)
                    || watch_root(&self.roots, path, max_depth(self.cfg))
                        .is_none_or(|(root, _)| !is_directory(root))
            });
        }
        for root in self.roots.clone() {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            self.scan(&root, max_depth(self.cfg), baseline, stop);
        }
    }

    fn scan(&mut self, dir: &Path, depth: usize, baseline: bool, stop: &AtomicBool) {
        if excluded(self.cfg, dir) || !is_directory(dir) {
            return;
        }
        let mut entries = WalkDir::new(dir)
            .follow_links(false)
            .follow_root_links(false)
            .max_depth(depth)
            .into_iter();
        while !stop.load(Ordering::Relaxed) {
            let Some(entry) = entries.next() else {
                break;
            };
            let Ok(entry) = entry else {
                continue;
            };
            if entry.depth() == 0 {
                continue;
            }
            let path = entry.path();
            if is_temporary(path) || excluded(self.cfg, path) {
                if entry.file_type().is_dir() && entry.depth() < depth {
                    entries.skip_current_dir();
                }
                continue;
            }
            if entry.file_type().is_file()
                && has_image_extension(path)
                && let Ok(Some(sig)) = symlink_metadata(path).map(|metadata| signature(&metadata))
            {
                if baseline {
                    self.known.entry(entry.into_path()).or_insert(sig);
                } else {
                    self.offer(entry.into_path(), sig);
                }
            }
        }
    }

    fn offer(&mut self, path: PathBuf, sig: Signature) {
        if self.known.get(&path) == Some(&sig) {
            return;
        }
        let entry = self.pending.entry(path).or_insert_with(|| Pending {
            signature: sig,
            since: Instant::now(),
        });
        if entry.signature != sig {
            entry.signature = sig;
            entry.since = Instant::now();
        }
    }

    fn settled(
        &mut self,
        now: Instant,
        stop: &AtomicBool,
        mut can_open: impl FnMut(&Path) -> bool,
    ) -> Vec<DiscoveredFile> {
        let mut ready = Vec::new();
        let known = &mut self.known;
        self.pending.retain(|path, p| {
            if stop.load(Ordering::Relaxed) {
                return true;
            }
            let sig = match symlink_metadata(path).map(|metadata| signature(&metadata)) {
                Ok(Some(sig)) => sig,
                Ok(None) => return false,
                Err(e) => {
                    return !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory);
                }
            };
            if known.get(path) == Some(&sig) {
                return false;
            }
            if sig != p.signature {
                p.signature = sig;
                p.since = now;
                return true;
            }
            if now.duration_since(p.since) < self.cfg.settle {
                return true;
            }
            let Some((root, _)) = watch_root(&self.roots, path, max_depth(self.cfg)) else {
                return false;
            };
            if !allowed_ancestors(path, root) {
                return false;
            }
            // Retry locked files at the next poll, even if no notification arrives.
            if !can_open(path) {
                return true;
            }
            let Some(relative) = path_under(path, root) else {
                return false;
            };
            let relative = root
                .file_name()
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(relative);
            known.insert(path.clone(), sig);
            ready.push(DiscoveredFile {
                path: path.clone(),
                relative,
            });
            false
        });
        ready.sort_by(|a, b| a.path.cmp(&b.path));
        ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{CreateKind, Flag};

    fn config(root: PathBuf) -> WatchConfig {
        WatchConfig {
            roots: vec![root],
            recursive: true,
            exclude: Vec::new(),
            settle: Duration::ZERO,
            initial_scan: false,
        }
    }

    fn tracker(cfg: &WatchConfig) -> Tracker<'_> {
        Tracker::new(&cfg.roots, cfg)
    }

    fn apply_event(tracker: &mut Tracker<'_>, kind: EventKind, path: PathBuf) {
        let (tx, rx) = mpsc::sync_channel(1);
        let needs_rescan = AtomicBool::new(false);
        forward_event(
            Ok(notify::Event::new(kind).add_path(path)),
            &tx,
            &needs_rescan,
        );
        assert!(!needs_rescan.load(Ordering::Relaxed));
        tracker.apply(
            rx.try_recv().expect("notification"),
            &AtomicBool::new(false),
        );
    }

    fn ready(tracker: &mut Tracker<'_>) -> Vec<PathBuf> {
        tracker
            .settled(Instant::now(), &AtomicBool::new(false), |_| true)
            .into_iter()
            .map(|file| file.relative)
            .collect()
    }

    fn photo(path: &Path) {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, b"photo").expect("write");
    }

    #[test]
    fn available_roots_continue_and_recover_without_overlapping_or_output_inputs() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("root");
        let nested = root.join("nested");
        let output = root.join("copies");
        let offline = dir.path().join("offline");
        let away = dir.path().join("away");
        photo(&nested.join("baseline.jpg"));
        photo(&output.join("earlier-copy.jpg"));
        let mut cfg = config(root.clone());
        cfg.roots.extend([nested.clone(), root, offline.clone()]);
        cfg.exclude
            .push(crate::paths::resolve(&output).expect("output"));
        let stop = AtomicBool::new(false);
        let (availability, states) = mpsc::channel();
        let (ready, files) = mpsc::channel();
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                watch_available(
                    &cfg,
                    &stop,
                    |state| {
                        let _ = availability.send(state);
                    },
                    |batch| {
                        let _ = ready.send(batch);
                    },
                )
            });
            let check = || -> Result<(), Box<dyn std::error::Error>> {
                let timeout = Duration::from_secs(10);
                let first = states.recv_timeout(timeout)?;
                photo(&nested.join("new.jpg"));
                photo(&output.join("new-copy.jpg"));
                let first_batch = files.recv_timeout(timeout)?;
                // A folder that appears later brings its own existing photos.
                photo(&away.join("existing.jpg"));
                std::fs::rename(&away, &offline)?;
                let recovered = states.recv_timeout(timeout)?;
                // Disconnected, changed elsewhere and connected again.
                std::fs::rename(&offline, &away)?;
                let lost = states.recv_timeout(timeout)?;
                photo(&away.join("reconnected.jpg"));
                std::fs::rename(&away, &offline)?;
                let again = states.recv_timeout(timeout)?;
                let next_batch = files.recv_timeout(timeout)?;
                assert_eq!(lost, [true, true, true, false]);
                assert_eq!(again, [true, true, true, true]);
                assert_eq!(first, [true, true, true, false]);
                assert_eq!(recovered, [true, true, true, true]);
                assert_eq!(first_batch.len(), 1);
                assert!(first_batch[0].path.ends_with("nested/new.jpg"));
                assert_eq!(next_batch.len(), 1);
                assert!(next_batch[0].path.ends_with("offline/reconnected.jpg"));
                Ok(())
            };
            // A failed assertion must also release the scoped worker.
            let checked = std::panic::catch_unwind(check);
            stop.store(true, Ordering::Relaxed);
            worker
                .join()
                .expect("watch thread")
                .expect("watch succeeded");
            checked.expect("watch assertions").expect("watch events");
        });
    }

    #[test]
    fn copy_destination_rejects_missing_equal_and_containing_paths() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("source");
        let output = root.join("copies");
        std::fs::create_dir_all(&output).expect("dirs");
        let roots = [root.clone()];
        assert_eq!(
            copy_destination(None, &roots),
            Err(DestinationError::Missing)
        );
        assert_eq!(
            copy_destination(Some(&root.join("missing")), &roots),
            Err(DestinationError::Unavailable)
        );
        assert_eq!(
            copy_destination(Some(&root), &roots),
            Err(DestinationError::ContainsSource)
        );
        assert_eq!(
            copy_destination(Some(dir.path()), &roots),
            Err(DestinationError::ContainsSource)
        );
        assert_eq!(
            copy_destination(Some(dir.path()), &[dir.path().join("offline")]),
            Err(DestinationError::ContainsSource)
        );
        assert_eq!(
            copy_destination(Some(&output), &roots).expect("nested output"),
            crate::paths::resolve(&output).expect("canonical")
        );
        #[cfg(windows)]
        assert_eq!(
            copy_destination(Some(&root), &[dir.path().join("SOURCE")]),
            Err(DestinationError::ContainsSource)
        );
    }

    #[test]
    fn rescans_after_pathless_overflow_and_watcher_error() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("root");
        let existing = root.join("existing.jpg");
        photo(&existing);
        let cfg = config(root.clone());
        let mut tracker = tracker(&cfg);
        let stop = AtomicBool::new(false);
        tracker.scan_roots(true, &stop);
        let (tx, _rx) = mpsc::sync_channel(1);
        let needs_rescan = AtomicBool::new(false);

        photo(&root.join("overflow.png"));
        forward_event(
            Ok(notify::Event::new(EventKind::Other).set_flag(Flag::Rescan)),
            &tx,
            &needs_rescan,
        );
        assert!(
            needs_rescan.swap(false, Ordering::Relaxed),
            "overflow was dropped"
        );
        tracker.scan_roots(false, &stop);
        assert_eq!(ready(&mut tracker), [PathBuf::from("root/overflow.png")]);

        photo(&root.join("error.gif"));
        forward_event(
            Err(notify::Error::generic("lost events")),
            &tx,
            &needs_rescan,
        );
        assert!(
            needs_rescan.swap(false, Ordering::Relaxed),
            "watcher error was dropped"
        );
        tracker.scan_roots(false, &stop);
        assert_eq!(ready(&mut tracker), [PathBuf::from("root/error.gif")]);

        std::fs::write(existing, b"changed size").expect("write");
        tracker.scan_roots(false, &stop);
        assert_eq!(ready(&mut tracker), [PathBuf::from("root/existing.jpg")]);
        tracker.scan_roots(false, &stop);
        assert!(ready(&mut tracker).is_empty());
    }

    #[test]
    fn full_watch_queue_requests_rescan() {
        let (tx, _rx) = mpsc::sync_channel(1);
        let needs_rescan = AtomicBool::new(false);
        let event =
            || notify::Event::new(EventKind::Create(CreateKind::File)).add_path("photo.jpg".into());
        forward_event(Ok(event()), &tx, &needs_rescan);
        assert!(!needs_rescan.load(Ordering::Relaxed));
        forward_event(Ok(event()), &tx, &needs_rescan);
        assert!(needs_rescan.load(Ordering::Relaxed));
    }

    #[test]
    fn startup_rescan_catches_files_arriving_after_baseline() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("root");
        let existing = root.join("existing.jpg");
        photo(&existing);
        let cfg = config(root.clone());
        let mut tracker = tracker(&cfg);
        let stop = AtomicBool::new(false);
        tracker.scan_roots(true, &stop);

        photo(&root.join("during_registration.avif"));
        tracker.scan_roots(false, &stop);
        assert_eq!(
            ready(&mut tracker),
            [PathBuf::from("root/during_registration.avif")]
        );
        apply_event(&mut tracker, EventKind::Modify(ModifyKind::Any), existing);
        assert!(ready(&mut tracker).is_empty());
    }

    #[test]
    fn retries_locked_file_without_another_event() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = crate::paths::resolve(dir.path()).expect("root");
        let cfg = config(root.clone());
        let mut tracker = tracker(&cfg);
        let path = root.join("photo.jpg");
        photo(&path);
        apply_event(&mut tracker, EventKind::Create(CreateKind::File), path);

        let now = Instant::now();
        let stop = AtomicBool::new(false);
        let mut attempted = false;
        assert!(
            tracker
                .settled(now, &stop, |_| {
                    attempted = true;
                    false
                })
                .is_empty()
        );
        assert!(attempted);
        assert_eq!(
            tracker.settled(now + POLL_INTERVAL, &stop, |_| true).len(),
            1,
            "locked photo was dropped"
        );
        assert!(
            tracker
                .settled(now + POLL_INTERVAL * 2, &stop, |_| true)
                .is_empty()
        );
    }

    #[test]
    fn discovers_photos_from_directory_rename_alone() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("root");
        let outside = dir.path().join("outside");
        std::fs::create_dir(&root).expect("root");
        let old_photo = outside.join("nested/photo.png");
        photo(&old_photo);
        File::options()
            .write(true)
            .open(old_photo)
            .expect("open")
            .set_times(
                std::fs::FileTimes::new()
                    .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(86_400)),
            )
            .expect("set old mtime");
        let cfg = config(root.clone());
        let mut tracker = tracker(&cfg);
        tracker.scan_roots(true, &AtomicBool::new(false));
        let moved = root.join("moved");
        std::fs::rename(outside, &moved).expect("move directory");
        apply_event(
            &mut tracker,
            EventKind::Modify(ModifyKind::Any),
            moved.clone(),
        );
        assert!(
            ready(&mut tracker).is_empty(),
            "ordinary directory modify triggered a scan"
        );
        apply_event(
            &mut tracker,
            EventKind::Modify(ModifyKind::Name(RenameMode::To)),
            moved,
        );
        assert_eq!(
            ready(&mut tracker),
            [PathBuf::from("root/moved/nested/photo.png")]
        );
    }

    #[test]
    fn ignores_temporary_names() {
        assert!(is_temporary(Path::new("a/.svelpix-tmp-1.jpg")));
        assert!(is_temporary(Path::new("a/photo.jpg.part")));
        assert!(is_temporary(Path::new("a/~$photo.jpg")));
        assert!(!is_temporary(Path::new("a/photo.jpg")));
    }

    #[test]
    fn skips_excluded_folders_and_temporary_names() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("root");
        let incoming = root.join("incoming");
        let out = incoming.join("out");
        let excluded_photo = out.join("excluded.jpg");
        let temporary_photo = incoming.join(".staging/hidden.jpg");
        photo(&excluded_photo);
        photo(&temporary_photo);
        photo(&incoming.join("photo.jpg.part"));
        photo(&incoming.join("visible.webp"));
        let mut cfg = config(root);
        cfg.exclude.push(out);
        let mut tracker = tracker(&cfg);
        apply_event(
            &mut tracker,
            EventKind::Create(CreateKind::File),
            excluded_photo,
        );
        apply_event(
            &mut tracker,
            EventKind::Create(CreateKind::File),
            temporary_photo,
        );
        assert!(ready(&mut tracker).is_empty());
        apply_event(
            &mut tracker,
            EventKind::Create(CreateKind::Folder),
            incoming,
        );
        assert_eq!(
            ready(&mut tracker),
            [PathBuf::from("root/incoming/visible.webp")]
        );
    }

    #[test]
    fn nonrecursive_watch_never_offers_subfolder_contents() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("root");
        let nested = root.join("nested");
        let nested_photo = nested.join("photo.jpg");
        photo(&nested_photo);
        photo(&root.join("top.gif"));
        let mut cfg = config(root);
        cfg.recursive = false;
        let mut tracker = tracker(&cfg);
        apply_event(&mut tracker, EventKind::Create(CreateKind::Any), nested);
        apply_event(
            &mut tracker,
            EventKind::Create(CreateKind::File),
            nested_photo,
        );
        assert!(ready(&mut tracker).is_empty());
        tracker.scan_roots(false, &AtomicBool::new(false));
        assert_eq!(ready(&mut tracker), [PathBuf::from("root/top.gif")]);
    }

    #[test]
    fn directory_scan_uses_depth_from_watch_root() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("root");
        let incoming = root.join("incoming");
        let mut deep = incoming.clone();
        for _ in 1..MAX_DEPTH - 1 {
            deep.push("d");
        }
        photo(&deep.join("at-limit.jpg"));
        let too_deep = deep.join("d/too-deep.jpg");
        photo(&too_deep);
        let cfg = config(root);
        let mut tracker = tracker(&cfg);
        apply_event(&mut tracker, EventKind::Create(CreateKind::File), too_deep);
        apply_event(
            &mut tracker,
            EventKind::Create(CreateKind::Folder),
            incoming,
        );
        let files = ready(&mut tracker);
        assert_eq!(files.len(), 1);
        assert!(files[0].ends_with("at-limit.jpg"));
    }

    #[test]
    fn native_watcher_reports_a_folder_moved_in() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("root");
        let outside = dir.path().join("outside");
        photo(&root.join("seed.jpg"));
        photo(&outside.join("nested/photo.png"));
        let mut cfg = config(root.clone());
        cfg.initial_scan = true;
        let stop = AtomicBool::new(false);
        let (tx, rx) = mpsc::channel();
        let timeout = Duration::from_secs(10);

        let observations = std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                watch(&cfg, &stop, |files| {
                    for file in files {
                        let _ = tx.send(file.relative);
                    }
                })
            });
            let observations = (|| {
                let startup = rx.recv_timeout(timeout)?;
                std::fs::rename(&outside, root.join("incoming"))?;
                let arrival = rx.recv_timeout(timeout)?;
                Ok::<_, Box<dyn std::error::Error>>((startup, arrival))
            })();
            stop.store(true, Ordering::Relaxed);
            worker.join().expect("watch thread").expect("watch");
            observations
        });
        let (startup, arrival) = observations.expect("startup and move notifications");
        assert_eq!(startup, PathBuf::from("root/seed.jpg"));
        assert_eq!(arrival, PathBuf::from("root/incoming/nested/photo.png"));
    }
}
