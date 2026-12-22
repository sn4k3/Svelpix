//! Current-user Explorer Send to shortcut.

use std::fs;
use std::io::{self, Write as _};
use std::os::windows::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::shell_link;

pub(crate) struct SendToShortcut(PathBuf);

impl SendToShortcut {
    pub(crate) fn for_current_user() -> io::Result<Self> {
        let app_data = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA is unavailable"))?;
        Ok(Self::in_folder(&app_data.join(r"Microsoft\Windows\SendTo")))
    }

    fn in_folder(folder: &Path) -> Self {
        let name = &svelpix_core::identity::identity().display_name;
        Self(folder.join(format!("{name}.lnk")))
    }

    pub(crate) fn is_enabled(&self) -> io::Result<bool> {
        match fs::symlink_metadata(&self.0) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn set_enabled(&self, enabled: bool) -> io::Result<()> {
        if !enabled {
            return match fs::remove_file(&self.0) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            };
        }
        if self.is_enabled()? {
            return Ok(());
        }

        let target = std::env::current_exe()?;
        let working_dir = parent(&target)?;
        let bytes = shell_link::encode(
            &target.as_os_str().encode_wide().collect::<Vec<_>>(),
            &working_dir.as_os_str().encode_wide().collect::<Vec<_>>(),
        )?;
        let folder = parent(&self.0)?;
        fs::create_dir_all(folder)?;
        let mut tmp = NamedTempFile::new_in(folder)?;
        tmp.write_all(&bytes)?;
        match tmp.persist_noclobber(&self.0) {
            Ok(_) => Ok(()),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(error.error),
        }
    }
}

fn parent(path: &Path) -> io::Result<&Path> {
    path.parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "shortcut path has no parent"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manages_only_the_brand_shortcut_in_the_injected_folder() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let folder = temp.path().join("SendTo");
        let shortcut = SendToShortcut::in_folder(&folder);
        let name = &svelpix_core::identity::identity().display_name;
        let expected = folder.join(format!("{name}.lnk"));

        assert!(!shortcut.is_enabled()?);
        shortcut.set_enabled(false)?;
        assert!(!folder.exists());
        shortcut.set_enabled(true)?;
        assert!(shortcut.is_enabled()?);
        assert_eq!(&fs::read(&expected)?[..4], &0x4cu32.to_le_bytes());

        fs::write(&expected, b"existing shortcut")?;
        shortcut.set_enabled(true)?;
        assert_eq!(fs::read(&expected)?, b"existing shortcut");
        let other = folder.join(format!("{name} other.lnk"));
        fs::write(&other, b"other shortcut")?;
        shortcut.set_enabled(false)?;
        shortcut.set_enabled(false)?;
        assert!(!shortcut.is_enabled()?);
        assert!(!expected.exists());
        assert_eq!(fs::read(&other)?, b"other shortcut");
        assert_eq!(fs::read_dir(folder)?.count(), 1);
        Ok(())
    }
}
