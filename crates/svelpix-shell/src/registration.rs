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

const ENVIRONMENT: &str = "Environment";
const PATH_VALUE: &str = "Path";
const VALUE_NOT_FOUND: i32 = 0x8007_0002u32 as i32;

fn path_folder(folder: &Path) -> io::Result<&str> {
    folder
        .to_str()
        .filter(|s| !s.is_empty() && !s.contains([';', '\0']))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid folder for PATH"))
}

fn expand_variables(mut entry: &str, variable: &impl Fn(&str) -> Option<String>) -> String {
    let mut expanded = String::new();
    while let Some((before, rest)) = entry.split_once('%') {
        expanded.push_str(before);
        let Some((name, after)) = rest.split_once('%') else {
            expanded.push('%');
            expanded.push_str(rest);
            return expanded;
        };
        if let Some(value) = variable(name) {
            expanded.push_str(&value);
        } else {
            expanded.push('%');
            expanded.push_str(name);
            expanded.push('%');
        }
        entry = after;
    }
    expanded.push_str(entry);
    expanded
}

fn unquote(entry: &str) -> &str {
    entry
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(entry)
}

fn matches_folder(entry: &str, folder: &str, variable: &impl Fn(&str) -> Option<String>) -> bool {
    let expanded = expand_variables(unquote(entry.trim_end_matches('\\')), variable);
    let mut entry = unquote(expanded.trim_end_matches('\\'))
        .trim_end_matches('\\')
        .chars();
    let mut folder = folder.trim_end_matches('\\').chars();
    loop {
        match (entry.next(), folder.next()) {
            (None, None) => return true,
            (Some(a), Some(b))
                if a == b
                    || a.to_uppercase().eq(b.to_uppercase())
                    || a.to_lowercase().eq(b.to_lowercase()) => {}
            _ => return false,
        }
    }
}

fn edit_path(
    path: Option<&str>,
    folder: &str,
    enabled: bool,
    variable: &impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let matches = |entry| matches_folder(entry, folder, variable);
    let present = path.is_some_and(|path| path.split(';').any(matches));
    match (enabled, present, path) {
        (true, false, Some(path)) => Some(format!("{path};{folder}")),
        (true, false, None) => Some(folder.to_owned()),
        (false, true, Some(path)) => Some(
            path.split(';')
                .filter(|entry| !matches(entry))
                .collect::<Vec<_>>()
                .join(";"),
        ),
        _ => None,
    }
}

fn read_path(
    key: &windows_registry::Key,
) -> io::Result<Option<(String, windows_registry::Type, usize)>> {
    use windows_registry::Type;
    let value = match key.get_value(PATH_VALUE) {
        Ok(value) => value,
        Err(error) if error.code().0 == VALUE_NOT_FOUND => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let kind = value.ty();
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid registry PATH");
    if !matches!(kind, Type::String | Type::ExpandString) || value.len() % 2 != 0 {
        return Err(invalid());
    }
    let wide = value.as_wide();
    let terminators = wide.iter().rev().take_while(|&&unit| unit == 0).count();
    let content = &wide[..wide.len() - terminators];
    if content.contains(&0) {
        return Err(invalid());
    }
    let text = String::from_utf16(content).map_err(|_| invalid())?;
    Ok(Some((text, kind, terminators)))
}

/// Whether the folder is already in the current user's PATH.
pub fn user_path_contains(folder: &Path) -> io::Result<bool> {
    let folder = path_folder(folder)?;
    let key = CURRENT_USER.open(ENVIRONMENT)?;
    Ok(read_path(&key)?.is_some_and(|(path, _, _)| {
        path.split(';')
            .any(|entry| matches_folder(entry, folder, &|name| std::env::var(name).ok()))
    }))
}

/// Set membership in the current user's PATH without rewriting unrelated entries.
pub fn set_user_path(folder: &Path, enabled: bool) -> io::Result<()> {
    let folder = path_folder(folder)?;
    let key = CURRENT_USER.options().read().write().open(ENVIRONMENT)?;
    let current = read_path(&key)?;
    let Some(edited) = edit_path(
        current.as_ref().map(|(text, _, _)| text.as_str()),
        folder,
        enabled,
        &|name| std::env::var(name).ok(),
    ) else {
        return Ok(());
    };
    let (kind, terminators) = current
        .map_or((windows_registry::Type::ExpandString, 1), |(_, kind, n)| {
            (kind, n)
        });
    let bytes: Vec<_> = edited
        .encode_utf16()
        .chain(std::iter::repeat_n(0, terminators))
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut value = windows_registry::Value::from(bytes.as_slice());
    value.set_ty(kind);
    key.set_value(PATH_VALUE, &value)?;
    broadcast_environment();
    Ok(())
}

/// Tell running programs about the change. PATH is already saved, so a window
/// that does not answer in time is not an error.
fn broadcast_environment() {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    };
    let environment = windows::core::w!("Environment");
    // SAFETY: the message takes a pointer to a static, null-terminated UTF-16 string.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(environment.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            1000,
            None,
        )
    };
}

/// Class id of the extension, as in `installer/windows/Package.wxs`.
pub const CLSID: &str = "{7E1C5B0A-3F0D-4C8E-A1B6-52D94E0F7C31}";
/// The DLL next to the desktop executable.
pub const DLL_NAME: &str = "svelpix_shell.dll";
/// Start of the name of the copy Explorer loads.
pub const COPY_PREFIX: &str = "svelpix_shell-";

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
    fn path_removes_only_matching_entries() {
        let variables = |name: &str| {
            name.eq_ignore_ascii_case("APPS")
                .then(|| r"C:\Tools".into())
        };
        let path = r#";"%APPS%\App\";;%UNSET%;c:\TOOLS\app; "keep" ;"#;
        assert_eq!(
            edit_path(Some(path), r"C:\Tools\App", false, &variables).as_deref(),
            Some(r#";;%UNSET%; "keep" ;"#)
        );
        assert_eq!(
            edit_path(Some(path), r"C:\Tools\App", true, &variables),
            None
        );
        assert!(path_folder(Path::new(r"C:\Tools;a")).is_err());
    }

    #[test]
    fn path_appends_and_preserves_empty_entries() {
        let variables = |_: &str| None;
        let folder = r"C:\Program Files\App";
        assert_eq!(
            edit_path(None, folder, true, &variables).as_deref(),
            Some(folder)
        );
        assert_eq!(
            edit_path(Some(""), folder, true, &variables),
            Some(format!(";{folder}"))
        );
        assert_eq!(
            edit_path(Some(r#""other";;"#), folder, true, &variables),
            Some(format!(r#""other";;;{folder}"#))
        );
        assert_eq!(edit_path(Some("other"), folder, false, &variables), None);
        assert_eq!(edit_path(None, folder, false, &variables), None);
    }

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
