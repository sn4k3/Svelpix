//! Per-user ownership and launch handoff. The OS releases both locks on exit,
//! including after a crash. Only the desktop process participates.
use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use async_channel::Sender;
use directories::BaseDirs;
use notify::{EventKind, RecursiveMode, Watcher};
use svelpix_runtime::settings::STORAGE_KEY;
use tempfile::{NamedTempFile, TempDir};

pub struct Instance {
    // Drop the watcher before its directory and release ownership last.
    _watcher: notify::RecommendedWatcher,
    _inbox: TempDir,
    _owner: File,
}

pub fn acquire(paths: &[PathBuf], sender: Sender<Vec<PathBuf>>) -> io::Result<Option<Instance>> {
    let dirs = BaseDirs::new().ok_or_else(|| io::Error::other("missing user directory"))?;
    let root = dirs
        .runtime_dir()
        .unwrap_or(dirs.data_local_dir())
        .join(STORAGE_KEY)
        .join("desktop");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(&root)?;
    acquire_in(&root, paths, sender)
}

fn acquire_in(
    root: &Path,
    paths: &[PathBuf],
    sender: Sender<Vec<PathBuf>>,
) -> io::Result<Option<Instance>> {
    let open = |name| {
        File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(root.join(name))
    };
    // Serialize the short startup phase so simultaneous launches cannot send
    // anything until the primary has installed its watcher.
    let mut gate = open("startup.lock")?;
    gate.lock()?;
    let owner = open("ui.lock")?;
    match owner.try_lock() {
        Ok(()) => {}
        Err(TryLockError::Error(error)) => return Err(error),
        Err(TryLockError::WouldBlock) => {
            let mut name = String::new();
            gate.read_to_string(&mut name)?;
            if !name.starts_with("launch-") || Path::new(&name).file_name() != Some(name.as_ref()) {
                return Err(io::Error::other("invalid desktop endpoint"));
            }
            forward(root, &root.join(name), paths)?;
            return Ok(None);
        }
    }

    // A new inbox prevents stale requests from replaying after a crash.
    let inbox = tempfile::Builder::new()
        .prefix("launch-")
        .tempdir_in(root)?;
    let dir = inbox.path().to_owned();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        match event {
            Ok(event) if matches!(event.kind, EventKind::Access(_) | EventKind::Remove(_)) => {
                return;
            }
            Err(error) => eprintln!("desktop watcher: {error}"),
            _ => {}
        }
        if let Err(error) = drain(&dir, &sender) {
            eprintln!("desktop request: {error}");
        }
    })
    .map_err(io::Error::other)?;
    watcher
        .watch(inbox.path(), RecursiveMode::NonRecursive)
        .map_err(io::Error::other)?;
    gate.set_len(0)?;
    gate.write_all(
        inbox
            .path()
            .file_name()
            .expect("temporary directory")
            .as_encoded_bytes(),
    )?;
    Ok(Some(Instance {
        _watcher: watcher,
        _inbox: inbox,
        _owner: owner,
    }))
}

fn forward(root: &Path, inbox: &Path, paths: &[PathBuf]) -> io::Result<()> {
    // Resolve in the caller's working directory, preserving non-UTF-8 names.
    let names = paths
        .iter()
        .map(|p| std::path::absolute(p).map(PathBuf::into_os_string))
        .collect::<io::Result<Vec<_>>>()?;
    let mut request = NamedTempFile::new_in(root)?;
    serde_json::to_writer(&mut request, &names)?;
    let destination = inbox.join(request.path().file_name().expect("temporary file"));
    request
        .persist_noclobber(destination)
        .map_err(|e| e.error)?;
    Ok(())
}

fn drain(dir: &Path, sender: &Sender<Vec<PathBuf>>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let names: Vec<OsString> = serde_json::from_slice(&fs::read(&path)?)?;
        fs::remove_file(path)?;
        if sender
            .try_send(names.into_iter().map(PathBuf::from).collect())
            .is_err()
        {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn forwards_launch_and_releases_ownership() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let (sender, receiver) = async_channel::unbounded();
        let launch = |paths: &[PathBuf]| acquire_in(dir.path(), paths, sender.clone());
        let primary = launch(&[])?.expect("first launch");
        let photo = PathBuf::from("férias 01.jpg");
        for paths in [vec![photo], vec![]] {
            assert!(launch(&paths)?.is_none());
            let deadline = Instant::now() + Duration::from_secs(8);
            while receiver.is_empty() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            let expected = paths
                .iter()
                .map(std::path::absolute)
                .collect::<io::Result<Vec<_>>>()?;
            assert_eq!(receiver.try_recv().expect("forwarded request"), expected);
        }
        drop(primary);
        assert!(launch(&[])?.is_some());
        Ok(())
    }
}
