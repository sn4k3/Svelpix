//! Per-user ownership and launch handoff. The OS releases both locks on exit,
//! including after a crash. Only the desktop process participates.
use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Write};
use std::path::Path;

use async_channel::Sender;
use directories::BaseDirs;
use notify::{EventKind, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use svelpix_runtime::settings::STORAGE_KEY;
use tempfile::{NamedTempFile, TempDir};

/// Where the files of a launch go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Open {
    /// The queue, starting on its own when automatic runs are on.
    #[default]
    Auto,
    /// The queue, waiting for an explicit start.
    Queue,
    /// The Convert list, which never starts on its own.
    Convert,
}

/// How a Windows sign-in launch asked the window to open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignInLaunch {
    Minimized,
    Tray,
}

/// What a start of the app asks for; sent to the running app if there is one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launch {
    /// `OsString`, so names that are not valid Unicode survive.
    pub paths: Vec<OsString>,
    pub open: Open,
    /// Localized message to show with the files.
    pub notice: Option<String>,
    #[serde(default)]
    pub sign_in: Option<SignInLaunch>,
}

/// What the running app is asked to do from outside its window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Launch(Launch),
    Tray(crate::tray::Event),
}

pub struct Instance {
    // Drop the watcher before its directory and release ownership last.
    _watcher: notify::RecommendedWatcher,
    _inbox: TempDir,
    _owner: File,
}

pub fn acquire(launch: &Launch, sender: Sender<Request>) -> io::Result<Option<Instance>> {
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
    acquire_in(&root, launch, sender)
}

fn acquire_in(
    root: &Path,
    launch: &Launch,
    sender: Sender<Request>,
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
            if launch.sign_in.is_some() {
                return Ok(None);
            }
            let mut name = String::new();
            gate.read_to_string(&mut name)?;
            if !name.starts_with("launch-") || Path::new(&name).file_name() != Some(name.as_ref()) {
                return Err(io::Error::other("invalid desktop endpoint"));
            }
            forward(root, &root.join(name), launch)?;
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

fn forward(root: &Path, inbox: &Path, launch: &Launch) -> io::Result<()> {
    // Resolve in the caller's working directory, preserving non-UTF-8 names.
    let mut launch = launch.clone();
    for path in &mut launch.paths {
        *path = std::path::absolute(&*path)?.into_os_string();
    }
    let mut request = NamedTempFile::new_in(root)?;
    serde_json::to_writer(&mut request, &launch)?;
    let destination = inbox.join(request.path().file_name().expect("temporary file"));
    request
        .persist_noclobber(destination)
        .map_err(|e| e.error)?;
    Ok(())
}

fn drain(dir: &Path, sender: &Sender<Request>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let launch: Launch = serde_json::from_slice(&fs::read(&path)?)?;
        fs::remove_file(path)?;
        if sender.try_send(Request::Launch(launch)).is_err() {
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
        let start = |launch: &Launch| acquire_in(dir.path(), launch, sender.clone());
        let primary = start(&Launch::default())?.expect("first launch");
        let photos = Launch {
            paths: vec!["férias 01.jpg".into()],
            open: Open::Convert,
            notice: Some("é".into()),
            ..Launch::default()
        };
        assert!(
            start(&Launch {
                sign_in: Some(SignInLaunch::Minimized),
                ..Launch::default()
            })?
            .is_none()
        );
        assert!(
            start(&Launch {
                sign_in: Some(SignInLaunch::Tray),
                ..Launch::default()
            })?
            .is_none()
        );
        for launch in [photos, Launch::default()] {
            assert!(start(&launch)?.is_none());
            let deadline = Instant::now() + Duration::from_secs(8);
            while receiver.is_empty() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            let mut expected = launch;
            for path in &mut expected.paths {
                *path = std::path::absolute(&*path)?.into_os_string();
            }
            assert_eq!(
                receiver.try_recv().expect("forwarded request"),
                Request::Launch(expected)
            );
        }
        drop(primary);
        assert!(start(&Launch::default())?.is_some());
        Ok(())
    }
}
