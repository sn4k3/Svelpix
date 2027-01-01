//! Windows Explorer context menu.
//!
//! Explorer loads this crate as a DLL, so it does as little as possible: it
//! shows the menu the desktop app saved ([`Menu`]) and, on a click, saves the
//! selection ([`Request`]) and starts the desktop app with it. Profiles,
//! formats and labels are plain data here; no image is ever opened.
//!
//! The desktop app links the same crate for the types, the registration and
//! the taskbar button of its windows.
//! See docs/adr/0019-explorer-context-menu.md.

use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[cfg(windows)]
mod extension;
#[cfg(windows)]
pub mod registration;
#[cfg(windows)]
pub mod taskbar;

/// Folder under the local application data folder; the desktop app's own.
pub const STORAGE_KEY: &str = "svelpix";
/// Argument before the request file when Explorer starts the desktop app.
pub const REQUEST_ARG: &str = "--explorer";
pub const MENU_VERSION: u32 = 1;
/// Names of the files in [`folder`], for the uninstall step that removes them.
pub const MENU_FILE: &str = "menu.json";
pub const REQUEST_PREFIX: &str = "request-";
/// A menu file larger than this is not ours.
const MAX_MENU_BYTES: u64 = 1024 * 1024;

/// Icons embedded in the DLL, by resource id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Icon {
    App = 1,
    Compress = 2,
    Convert = 3,
    Lossless = 4,
    MaximumQuality = 5,
    Balanced = 6,
    HighCompression = 7,
    MaximumCompression = 8,
    Inspect = 9,
    WebSharing = 10,
}

/// One line of the menu: a submenu when it has children, else a command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub title: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "known_icon"
    )]
    pub icon: Option<Icon>,
    /// Draw a line above this entry of a submenu.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub separator: bool,
    /// Returned unchanged in the [`Request`]; only the desktop app reads it.
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub command: serde_json::Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Entry>,
}

/// An icon this build does not have is left out. Explorer can still hold an
/// older DLL than the app that saved the menu, and must not lose the menu.
fn known_icon<'de, D: serde::Deserializer<'de>>(source: D) -> Result<Option<Icon>, D::Error> {
    let icon = serde_json::Value::deserialize(source)?;
    Ok(serde_json::from_value(icon).ok())
}

/// The menu the desktop app saves whenever something in it changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Menu {
    pub version: u32,
    /// Desktop executable started on a click.
    pub program: PathBuf,
    /// Settings file the menu was made from.
    pub settings: Option<PathBuf>,
    pub root: Entry,
}

/// A click: what to do with which files and folders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub settings: Option<PathBuf>,
    pub command: serde_json::Value,
    /// `OsString`, so names that are not valid Unicode survive.
    pub paths: Vec<OsString>,
}

/// Folder for the menu, pending requests and the DLL copy Explorer loads.
pub fn folder() -> io::Result<PathBuf> {
    directories::BaseDirs::new()
        .map(|d| d.data_local_dir().join(STORAGE_KEY).join("explorer"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing user directory"))
}

impl Menu {
    pub fn load(folder: &Path) -> io::Result<Self> {
        let path = folder.join(MENU_FILE);
        if std::fs::metadata(&path)?.len() > MAX_MENU_BYTES {
            return Err(io::Error::other("menu file too large"));
        }
        let menu: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        if menu.version != MENU_VERSION {
            return Err(io::Error::other("unknown menu version"));
        }
        Ok(menu)
    }

    /// Replace the saved menu in one step.
    pub fn save(&self, folder: &Path) -> io::Result<()> {
        std::fs::create_dir_all(folder)?;
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer(&mut file, self)?;
        file.persist(folder.join(MENU_FILE)).map_err(|e| e.error)?;
        Ok(())
    }
}

impl Request {
    /// Save for the desktop app, which deletes the file when it reads it.
    pub fn save(&self, folder: &Path) -> io::Result<PathBuf> {
        let mut file = tempfile::Builder::new()
            .prefix(REQUEST_PREFIX)
            .suffix(".json")
            .tempfile_in(folder)?;
        serde_json::to_writer(&mut file, self)?;
        file.flush()?;
        file.into_temp_path().keep().map_err(|e| e.error)
    }

    /// Read and delete a request. Any other file is refused and left alone.
    pub fn take(path: &Path) -> io::Result<Self> {
        let ours = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(REQUEST_PREFIX) && n.ends_with(".json"));
        if !ours {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not an Explorer request file",
            ));
        }
        let request = serde_json::from_slice(&std::fs::read(path)?)?;
        std::fs::remove_file(path)?;
        Ok(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_round_trips_and_rejects_other_versions() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut menu = Menu {
            version: MENU_VERSION,
            program: "app.exe".into(),
            settings: None,
            root: Entry {
                title: "Férias & más".into(),
                icon: Some(Icon::App),
                separator: false,
                command: serde_json::Value::Null,
                children: vec![Entry {
                    title: "Balanced".into(),
                    icon: None,
                    separator: true,
                    command: serde_json::json!({ "x": [1, "é"] }),
                    children: Vec::new(),
                }],
            },
        };
        menu.save(dir.path())?;
        assert_eq!(Menu::load(dir.path())?, menu);
        menu.version += 1;
        menu.save(dir.path())?;
        assert!(Menu::load(dir.path()).is_err());
        Ok(())
    }

    #[test]
    fn unknown_icons_do_not_hide_the_menu() -> io::Result<()> {
        let entry: Entry = serde_json::from_str(r#"{ "title": "x", "icon": "from_the_future" }"#)?;
        assert_eq!((entry.title.as_str(), entry.icon), ("x", None));
        let entry: Entry = serde_json::from_str(r#"{ "title": "x", "icon": "balanced" }"#)?;
        assert_eq!(entry.icon, Some(Icon::Balanced));
        Ok(())
    }

    #[test]
    fn request_is_consumed_once_and_other_files_are_left_alone() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        #[cfg(windows)]
        let odd = {
            use std::os::windows::ffi::OsStringExt as _;
            OsString::from_wide(&[0xd800, b'x'.into()])
        };
        #[cfg(not(windows))]
        let odd = OsString::from("x");
        let request = Request {
            settings: None,
            command: "open".into(),
            paths: vec!["férias 01.jpg".into(), odd],
        };
        let path = request.save(dir.path())?;
        assert_eq!(Request::take(&path)?, request);
        assert!(Request::take(&path).is_err());

        let photo = dir.path().join("photo.json");
        std::fs::write(&photo, b"{}")?;
        assert!(Request::take(&photo).is_err());
        assert!(photo.exists());
        Ok(())
    }
}
