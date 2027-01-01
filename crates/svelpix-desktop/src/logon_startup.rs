//! Startup registration for the current user: the Run key on Windows, an XDG
//! autostart entry on Linux and a LaunchAgent on macOS.

#[cfg(any(unix, test))]
#[cfg_attr(windows, allow(dead_code))]
mod unix;

use std::fmt;
use std::io;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;

#[cfg(windows)]
use svelpix_core::identity;
#[cfg(unix)]
pub fn mode() -> io::Result<LogonStart> {
    shared_entry()?;
    unix::mode()
}

#[cfg(unix)]
pub fn set_mode(mode: LogonStart) -> io::Result<()> {
    shared_entry()?;
    unix::set_mode(mode)
}
#[cfg(windows)]
use winsafe::{HKEY, RegistryValue, co};

/// Earlier Windows development builds wrote this argument; still recognized and
/// rewritten to one of the explicit arguments below when owned by this copy.
#[cfg(windows)]
pub const LEGACY_ARG: &str = "--start-minimized";
pub const MINIMIZED_ARG: &str = "--sign-in-minimized";
pub const TRAY_ARG: &str = "--sign-in-tray";
/// Run by the installer while it uninstalls (installer/windows/Package.wxs).
#[cfg(windows)]
pub const REMOVE_ARG: &str = "--remove-sign-in-startup";
#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// The start at sign-in preference, stored in the user's startup entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogonStart {
    #[default]
    Off,
    Minimized,
    Tray,
}

impl LogonStart {
    pub const DEFAULT: Self = Self::Off;

    fn arg(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::Minimized => Some(MINIMIZED_ARG),
            Self::Tray => Some(TRAY_ARG),
        }
    }
}

/// Why the startup entry was not written; carried by the returned error.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(windows, allow(dead_code))]
pub enum Refused {
    /// Something else wrote the file at this path.
    Foreign(PathBuf),
    /// The program runs from a copy that will not be there at the next login.
    Temporary,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Foreign(path) => write!(f, "not written by this app: {}", path.display()),
            Self::Temporary => f.write_str("the app runs from a temporary location"),
        }
    }
}

impl std::error::Error for Refused {}

/// Whether switching the tray icon off requires updating the sign-in setting.
pub fn when_tray_disabled(current: LogonStart) -> LogonStart {
    if current == LogonStart::Tray {
        LogonStart::Minimized
    } else {
        current
    }
}

/// The mode that replaces a legacy `--start-minimized` entry.
#[cfg(any(windows, test))]
pub fn migrated_legacy_mode(old_start_mode_was_tray: bool, tray_icon_enabled: bool) -> LogonStart {
    if old_start_mode_was_tray && tray_icon_enabled {
        LogonStart::Tray
    } else {
        LogonStart::Minimized
    }
}

/// The account has one startup entry and it does not name a settings folder,
/// so it starts the app with the usual one. A copy with a folder of its own
/// neither shows nor changes it.
fn shared_entry() -> io::Result<()> {
    if crate::instance::separate() {
        return Err(io::Error::other(
            "a copy with its own settings folder leaves the startup entry alone",
        ));
    }
    Ok(())
}

/// Read the current sign-in startup mode from the registry.
#[cfg(windows)]
pub fn mode() -> io::Result<LogonStart> {
    shared_entry()?;
    let exe = std::env::current_exe().ok();
    match read_value()? {
        None => Ok(LogonStart::Off),
        Some(value) => Ok(match parse_value(&value, exe.as_deref()) {
            Some(ParsedEntry::Minimized | ParsedEntry::LegacyMinimized) => LogonStart::Minimized,
            Some(ParsedEntry::Tray) => LogonStart::Tray,
            None => LogonStart::Off,
        }),
    }
}

/// Rewrite an older `--start-minimized` entry owned by this executable to the
/// explicit sign-in argument. Returns the migrated mode when it rewrote an
/// entry.
#[cfg(windows)]
pub fn rewrite_own_legacy(
    old_start_mode_was_tray: bool,
    tray_icon_enabled: bool,
) -> io::Result<Option<LogonStart>> {
    if crate::instance::separate() {
        return Ok(None);
    }
    let Some(value) = read_value()? else {
        return Ok(None);
    };
    let exe = std::env::current_exe()?;
    if parse_value(&value, Some(&exe)) != Some(ParsedEntry::LegacyMinimized) {
        return Ok(None);
    }
    let next = migrated_legacy_mode(old_start_mode_was_tray, tray_icon_enabled);
    set_mode(next)?;
    Ok(Some(next))
}

#[cfg(windows)]
pub fn set_mode(mode: LogonStart) -> io::Result<()> {
    shared_entry()?;
    let name = Some(identity().display_name.as_str());
    let Some(arg) = mode.arg() else {
        return remove(name);
    };
    let exe = std::env::current_exe()?;
    let path = exe
        .to_str()
        .ok_or_else(|| io::Error::other("executable path is not valid Unicode"))?;
    let command = command(path, arg);
    if command.encode_utf16().count() > 260 {
        return Err(io::Error::other(
            "startup command exceeds the Windows Run limit",
        ));
    }
    let (key, _) = HKEY::CURRENT_USER
        .RegCreateKeyEx(
            RUN_KEY,
            None,
            co::REG_OPTION::NON_VOLATILE,
            co::KEY::SET_VALUE,
            None,
        )
        .map_err(io::Error::other)?;
    key.RegSetValueEx(name, RegistryValue::Sz(command))
        .map_err(io::Error::other)
}

/// Remove the startup entry, but only when it starts this program: another
/// copy (a portable folder beside an installed one) keeps its own.
#[cfg(windows)]
pub fn remove_own() -> io::Result<()> {
    let name = Some(identity().display_name.as_str());
    let Some(value) = read_value()? else {
        return Ok(());
    };
    if parse_value(&value, Some(&std::env::current_exe()?)).is_some() {
        remove(name)
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn read_value() -> io::Result<Option<String>> {
    match HKEY::CURRENT_USER.RegGetValue(
        Some(RUN_KEY),
        Some(&identity().display_name),
        co::RRF::RT_REG_SZ,
    ) {
        Ok(RegistryValue::Sz(value)) => Ok(Some(value)),
        Ok(_) | Err(co::ERROR::FILE_NOT_FOUND) => Ok(None),
        Err(error) => Err(io::Error::other(error)),
    }
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParsedEntry {
    LegacyMinimized,
    Minimized,
    Tray,
}

#[cfg(windows)]
fn command(exe: &str, arg: &str) -> String {
    format!("\"{exe}\" {arg}")
}

/// Identify a startup entry owned by `exe` (case-insensitive on Windows).
#[cfg(windows)]
fn parse_value(value: &str, exe: Option<&Path>) -> Option<ParsedEntry> {
    let exe = exe?.to_str()?;
    let lower = value.to_lowercase();
    if lower == command(exe, TRAY_ARG).to_lowercase() {
        Some(ParsedEntry::Tray)
    } else if lower == command(exe, MINIMIZED_ARG).to_lowercase() {
        Some(ParsedEntry::Minimized)
    } else if lower == command(exe, LEGACY_ARG).to_lowercase() {
        Some(ParsedEntry::LegacyMinimized)
    } else {
        None
    }
}

#[cfg(windows)]
fn remove(name: Option<&str>) -> io::Result<()> {
    match HKEY::CURRENT_USER
        .RegOpenKeyEx(
            Some(RUN_KEY),
            co::REG_OPTION::NON_VOLATILE,
            co::KEY::SET_VALUE,
        )
        .and_then(|key| key.RegDeleteValue(name))
    {
        Ok(()) | Err(co::ERROR::FILE_NOT_FOUND) => Ok(()),
        Err(error) => Err(io::Error::other(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn only_the_entry_of_this_copy_is_recognized() {
        let exe = Path::new(r"C:\Programs\app\app-desktop.exe");
        assert_eq!(
            parse_value(
                r#""c:\programs\APP\app-desktop.exe" --start-minimized"#,
                Some(exe)
            ),
            Some(ParsedEntry::LegacyMinimized)
        );
        assert_eq!(
            parse_value(
                r#""c:\programs\APP\app-desktop.exe" --sign-in-minimized"#,
                Some(exe)
            ),
            Some(ParsedEntry::Minimized)
        );
        assert_eq!(
            parse_value(
                r#""c:\programs\APP\app-desktop.exe" --sign-in-tray"#,
                Some(exe)
            ),
            Some(ParsedEntry::Tray)
        );
        assert_eq!(
            parse_value(
                r#""D:\Portable\app-desktop.exe" --sign-in-minimized"#,
                Some(exe)
            ),
            None
        );
        assert_eq!(
            parse_value(r#""C:\Programs\app\app-desktop.exe" --other"#, Some(exe)),
            None
        );
    }

    #[test]
    fn tray_off_and_legacy_migration_keep_window_reachable() {
        assert_eq!(when_tray_disabled(LogonStart::Tray), LogonStart::Minimized);
        assert_eq!(
            when_tray_disabled(LogonStart::Minimized),
            LogonStart::Minimized
        );
        assert_eq!(when_tray_disabled(LogonStart::Off), LogonStart::Off);

        assert_eq!(migrated_legacy_mode(true, true), LogonStart::Tray);
        assert_eq!(migrated_legacy_mode(true, false), LogonStart::Minimized);
        assert_eq!(migrated_legacy_mode(false, true), LogonStart::Minimized);
        assert_eq!(migrated_legacy_mode(false, false), LogonStart::Minimized);
    }
}
