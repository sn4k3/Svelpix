//! Windows startup registration for the current user.

use std::io;
use std::path::Path;

use svelpix_core::identity;
use winsafe::{HKEY, RegistryValue, co};

/// Earlier development builds wrote this argument; still recognized and
/// rewritten to one of the explicit arguments below when owned by this copy.
pub const LEGACY_ARG: &str = "--start-minimized";
pub const MINIMIZED_ARG: &str = "--sign-in-minimized";
pub const TRAY_ARG: &str = "--sign-in-tray";
/// Run by the installer while it uninstalls (installer/windows/Package.wxs).
pub const REMOVE_ARG: &str = "--remove-sign-in-startup";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// The Start at Windows sign-in preference stored in the user's Run key.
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

/// Whether switching the tray icon off requires updating the sign-in setting.
pub fn when_tray_disabled(current: LogonStart) -> LogonStart {
    if current == LogonStart::Tray {
        LogonStart::Minimized
    } else {
        current
    }
}

/// The mode that replaces a legacy `--start-minimized` entry.
pub fn migrated_legacy_mode(old_start_mode_was_tray: bool, tray_icon_enabled: bool) -> LogonStart {
    if old_start_mode_was_tray && tray_icon_enabled {
        LogonStart::Tray
    } else {
        LogonStart::Minimized
    }
}

/// Read the current sign-in startup mode from the registry.
pub fn mode() -> io::Result<LogonStart> {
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
pub fn rewrite_own_legacy(
    old_start_mode_was_tray: bool,
    tray_icon_enabled: bool,
) -> io::Result<Option<LogonStart>> {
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

pub fn set_mode(mode: LogonStart) -> io::Result<()> {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParsedEntry {
    LegacyMinimized,
    Minimized,
    Tray,
}

fn command(exe: &str, arg: &str) -> String {
    format!("\"{exe}\" {arg}")
}

/// Identify a startup entry owned by `exe` (case-insensitive on Windows).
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
