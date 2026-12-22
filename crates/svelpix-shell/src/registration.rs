//! Per-user registration of the menu under `HKCU\Software\Classes`.
//!
//! Explorer keeps a loaded DLL locked until it exits. It therefore loads a
//! copy named after its contents, never the installed file, so updates and
//! uninstalls are not blocked.
#![allow(unsafe_code)]

use std::hash::{DefaultHasher, Hasher as _};
use std::io;
use std::path::{Path, PathBuf};

use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows_registry::CURRENT_USER;

/// Class id of the extension, as in `installer/windows/Package.wxs`.
pub const CLSID: &str = "{7E1C5B0A-3F0D-4C8E-A1B6-52D94E0F7C31}";
/// The DLL next to the desktop executable.
pub const DLL_NAME: &str = "svelpix_shell.dll";
const COPY_PREFIX: &str = "svelpix_shell-";

/// `HKCU` subkey of the extension class.
pub fn class_key() -> String {
    format!(r"Software\Classes\CLSID\{CLSID}")
}

/// `HKCU` subkeys that attach the menu to folders and to each extension.
pub fn handler_keys<'a>(extensions: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    std::iter::once("Directory".to_owned())
        .chain(
            extensions
                .into_iter()
                .map(|e| format!(r"SystemFileAssociations\.{e}")),
        )
        .map(|class| {
            let name = crate::STORAGE_KEY;
            format!(r"Software\Classes\{class}\shellex\ContextMenuHandlers\{name}")
        })
        .collect()
}

fn registered_dll() -> Option<PathBuf> {
    CURRENT_USER
        .open(format!(r"{}\InprocServer32", class_key()))
        .and_then(|key| key.get_string(""))
        .ok()
        .map(PathBuf::from)
}

pub fn is_enabled() -> bool {
    registered_dll().is_some()
}

/// Register the menu, or refresh it after an update. `dll` is the installed
/// file. Nothing is written when everything is already in place.
pub fn enable<'a>(dll: &Path, extensions: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
    let folder = crate::folder()?;
    let copy = copy_dll(dll, &folder)?;
    let handlers = handler_keys(extensions);
    let current = registered_dll().as_deref() == Some(copy.as_path())
        && handlers.iter().all(|key| {
            CURRENT_USER
                .open(key)
                .and_then(|key| key.get_string(""))
                .is_ok_and(|id| id == CLSID)
        });
    if !current {
        let server = CURRENT_USER
            .create(format!(r"{}\InprocServer32", class_key()))
            .map_err(io::Error::from)?;
        server.set_hstring("", &copy.as_path().into())?;
        server.set_string("ThreadingModel", "Apartment")?;
        for key in &handlers {
            CURRENT_USER.create(key)?.set_string("", CLSID)?;
        }
        notify_explorer();
    }
    remove_copies(&folder, Some(&copy));
    Ok(())
}

/// Remove the menu. Only the keys [`enable`] writes are deleted.
pub fn disable<'a>(extensions: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
    let mut keys = handler_keys(extensions);
    keys.push(class_key());
    let mut result = Ok(());
    for key in keys {
        if CURRENT_USER.open(&key).is_ok()
            && let Err(e) = CURRENT_USER.remove_tree(&key)
        {
            result = Err(e.into());
        }
    }
    notify_explorer();
    if let Ok(folder) = crate::folder() {
        remove_copies(&folder, None);
    }
    result
}

fn copy_dll(dll: &Path, folder: &Path) -> io::Result<PathBuf> {
    let bytes = std::fs::read(dll)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", dll.display())))?;
    let mut hash = DefaultHasher::new();
    hash.write(&bytes);
    let copy = folder.join(format!("{COPY_PREFIX}{:016x}.dll", hash.finish()));
    if !std::fs::read(&copy).is_ok_and(|existing| existing == bytes) {
        std::fs::create_dir_all(folder)?;
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        io::Write::write_all(&mut file, &bytes)?;
        file.persist(&copy).map_err(|e| e.error)?;
    }
    Ok(copy)
}

/// Delete earlier DLL copies. One that Explorer still holds stays until a
/// later start.
fn remove_copies(folder: &Path, keep: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        let ours = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(COPY_PREFIX) && n.ends_with(".dll"));
        if ours && Some(path.as_path()) != keep {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn notify_explorer() {
    // SAFETY: SHCNE_ASSOCCHANGED takes no item pointers.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dll_copies_are_named_by_content_and_stale_ones_removed() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let dll = dir.path().join(DLL_NAME);
        std::fs::write(&dll, b"one")?;
        let first = copy_dll(&dll, dir.path())?;
        assert_eq!(copy_dll(&dll, dir.path())?, first);
        std::fs::write(&dll, b"two")?;
        let second = copy_dll(&dll, dir.path())?;
        assert_ne!(first, second);
        let other = dir.path().join("other.dll");
        std::fs::write(&other, b"x")?;
        remove_copies(dir.path(), Some(&second));
        assert!(!first.exists());
        assert!(second.exists() && dll.exists() && other.exists());
        Ok(())
    }
}
