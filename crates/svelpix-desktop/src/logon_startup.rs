//! Windows startup registration for the current user.

use std::io;

use svelpix_core::identity;
use winsafe::{HKEY, RegistryValue, co};

pub const ARG: &str = "--start-minimized";
pub const DEFAULT_ENABLED: bool = false;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn enabled() -> io::Result<bool> {
    match HKEY::CURRENT_USER.RegGetValue(
        Some(RUN_KEY),
        Some(&identity().display_name),
        co::RRF::RT_REG_SZ,
    ) {
        Ok(_) => Ok(true),
        Err(co::ERROR::FILE_NOT_FOUND) => Ok(false),
        Err(error) => Err(io::Error::other(error)),
    }
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let name = Some(identity().display_name.as_str());
    if enabled {
        let exe = std::env::current_exe()?;
        let path = exe
            .to_str()
            .ok_or_else(|| io::Error::other("executable path is not valid Unicode"))?;
        let command = format!("\"{path}\" {ARG}");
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
        return key
            .RegSetValueEx(name, RegistryValue::Sz(command))
            .map_err(io::Error::other);
    }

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
