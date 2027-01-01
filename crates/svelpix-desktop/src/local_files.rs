//! What an uninstall removes from the local application data folder: the files
//! the app and its File Explorer menu created there, by name. Settings,
//! history and backups live in the roaming folder and are never touched.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use directories::BaseDirs;
use svelpix_shell::{MENU_FILE, Menu, REQUEST_PREFIX, STORAGE_KEY, registration::COPY_PREFIX};

/// The installer's request to remove them.
pub const REMOVE_ARG: &str = "--remove-local-files";

pub fn remove() -> io::Result<()> {
    let dirs = BaseDirs::new().ok_or_else(|| io::Error::other("missing user directory"))?;
    remove_in(
        &dirs.data_local_dir().join(STORAGE_KEY),
        &std::env::current_exe()?,
        &std::env::temp_dir(),
    );
    Ok(())
}

/// Everything here is best effort: what cannot be removed stays, and so does
/// every folder that is not empty.
fn remove_in(root: &Path, program: &Path, temp: &Path) {
    remove_instance_files(&root.join("desktop"));
    // Those of copies with a settings folder of their own.
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with("desktop-")
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
        {
            remove_instance_files(&entry.path());
        }
    }
    remove_menu_files(&root.join("explorer"), program, temp);
    remove_empty_dir(root);
}

/// The one-copy-at-a-time files. Left alone while a copy of the app runs: the
/// lock is what keeps a second one from starting.
fn remove_instance_files(folder: &Path) {
    let lock = folder.join("ui.lock");
    match File::options().read(true).write(true).open(&lock) {
        Ok(file) if matches!(file.try_lock(), Err(TryLockError::WouldBlock)) => return,
        _ => {}
    }
    // Inboxes that a stopped copy could not remove itself.
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let inbox = entry.file_name().to_string_lossy().starts_with("launch-")
            && entry.file_type().is_ok_and(|kind| kind.is_dir());
        if !inbox {
            continue;
        }
        for request in fs::read_dir(entry.path()).into_iter().flatten().flatten() {
            let _ = fs::remove_file(request.path());
        }
        remove_empty_dir(&entry.path());
    }
    let _ = fs::remove_file(folder.join("startup.lock"));
    let _ = fs::remove_file(lock);
    remove_empty_dir(folder);
}

/// The menu, its pending requests and the DLL copy Explorer loads. Left alone
/// while the menu starts another copy that is still there, such as a portable
/// folder beside an installed one.
fn remove_menu_files(folder: &Path, program: &Path, temp: &Path) {
    let another_copy = Menu::load(folder)
        .is_ok_and(|menu| menu.program.exists() && !same_file(&menu.program, program));
    if another_copy {
        return;
    }
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let dll = name.starts_with(COPY_PREFIX) && name.ends_with(".dll");
        let request = name.starts_with(REQUEST_PREFIX) && name.ends_with(".json");
        if !(dll || request || name == MENU_FILE || name == "job.lock")
            || !entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            continue;
        }
        // Explorer can still hold the DLL, which then cannot be deleted but
        // can be moved out of the way.
        if fs::remove_file(entry.path()).is_err() && dll {
            let _ = fs::rename(entry.path(), temp.join(name));
        }
    }
    remove_empty_dir(folder);
}

/// Removes `folder` unless something is in it. For a moment after its files are
/// deleted, Windows can still call it not empty (a scanner has one open, say),
/// so that answer is asked again for up to half a second.
fn remove_empty_dir(folder: &Path) {
    let until = Instant::now() + Duration::from_millis(500);
    while Instant::now() < until {
        match fs::remove_dir(folder) {
            Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => {
                thread::sleep(Duration::from_millis(10));
            }
            _ => return,
        }
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use svelpix_shell::{Entry, MENU_VERSION};

    const OWN: [&str; 8] = [
        "desktop-0123456789abcdef/startup.lock",
        "desktop-0123456789abcdef/ui.lock",
        "desktop/startup.lock",
        "desktop/ui.lock",
        "desktop/launch-abc/request",
        "explorer/job.lock",
        "explorer/request-abc.json",
        "explorer/svelpix_shell-0123456789abcdef.dll",
    ];

    /// What the app leaves behind, with a menu that starts `program`.
    fn left_behind(root: &Path, program: &Path) {
        for name in OWN {
            let path = root.join(name);
            fs::create_dir_all(path.parent().expect("folder")).expect("folder");
            fs::write(path, b"x").expect("file");
        }
        let root_entry: Entry = serde_json::from_str(r#"{ "title": "x" }"#).expect("entry");
        Menu {
            version: MENU_VERSION,
            program: program.to_path_buf(),
            settings: None,
            root: root_entry,
        }
        .save(&root.join("explorer"))
        .expect("menu");
    }

    #[test]
    fn everything_the_app_created_goes_and_anything_else_stays() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("svelpix");
        let program = dir.path().join("installed.exe");
        fs::write(&program, b"x").expect("program");

        left_behind(&root, &program);
        remove_in(&root, &program, dir.path());
        assert!(!root.exists());

        left_behind(&root, &program);
        let others = ["notes.txt", "desktop/mine.txt", "explorer/other.dll"];
        for name in others {
            fs::write(root.join(name), b"keep").expect("file");
        }
        remove_in(&root, &program, dir.path());
        for name in others {
            assert!(root.join(name).exists(), "{name}");
        }
        for name in OWN {
            assert!(!root.join(name).exists(), "{name}");
        }
        assert!(!root.join("explorer").join(MENU_FILE).exists());
    }

    #[test]
    fn a_folder_still_emptying_is_waited_for() {
        let dir = tempfile::tempdir().expect("tmp");
        let folder = dir.path().join("explorer");
        fs::create_dir(&folder).expect("folder");
        let file = folder.join("menu.json");
        fs::write(&file, b"x").expect("file");
        let later = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            fs::remove_file(file).expect("gone");
        });
        remove_empty_dir(&folder);
        later.join().expect("join");
        assert!(!folder.exists());
    }

    #[test]
    fn another_copy_keeps_its_menu_and_a_running_one_its_lock() {
        let dir = tempfile::tempdir().expect("tmp");
        let root = dir.path().join("svelpix");
        let program = dir.path().join("installed.exe");
        let portable = dir.path().join("portable.exe");
        fs::write(&program, b"x").expect("program");
        fs::write(&portable, b"x").expect("portable");
        left_behind(&root, &portable);
        let running = ["desktop", "desktop-0123456789abcdef"].map(|folder| {
            let lock = File::options()
                .read(true)
                .write(true)
                .open(root.join(folder).join("ui.lock"))
                .expect("lock");
            lock.lock().expect("held");
            lock
        });

        remove_in(&root, &program, dir.path());
        for name in OWN {
            assert!(root.join(name).exists(), "{name}");
        }

        // Once that copy is gone, so is its menu.
        drop(running);
        fs::remove_file(&portable).expect("gone");
        remove_in(&root, &program, dir.path());
        assert!(!root.exists());
    }
}
