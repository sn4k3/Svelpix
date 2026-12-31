//! Start at login on Linux (an XDG autostart entry) and macOS (a LaunchAgent).
//!
//! An entry carries the application identifier under [`OWNER_KEY`]. Only such
//! an entry is replaced or removed; anything else at that path is left alone.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use svelpix_core::identity;

use super::{LogonStart, MINIMIZED_ARG, Refused, TRAY_ARG};

const OWNER_KEY: &str = "X-Autostart-Owner";
/// Far larger than any entry written here.
const MAX_ENTRY_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    /// `$XDG_CONFIG_HOME/autostart/<app id>.desktop`
    Desktop,
    /// `~/Library/LaunchAgents/<app id>.plist`
    LaunchAgent,
}

const FORMAT: Format = if cfg!(target_os = "macos") {
    Format::LaunchAgent
} else {
    Format::Desktop
};

/// What is at the entry's path.
enum Existing {
    Absent,
    Own(String),
    Foreign,
}

/// Read the current login startup mode from the user's entry.
pub fn mode() -> io::Result<LogonStart> {
    mode_at(
        FORMAT,
        &entry_file()?,
        program().ok().as_deref(),
        identity::app_id(),
    )
}

pub fn set_mode(mode: LogonStart) -> io::Result<()> {
    let file = entry_file()?;
    let app_id = identity::app_id();
    match mode.arg() {
        None => remove_at(FORMAT, &file, app_id),
        Some(arg) => {
            let name = &identity::identity().display_name;
            let text = entry(FORMAT, &program()?, arg, name, app_id);
            write_at(FORMAT, &file, &text, app_id)
        }
    }
}

fn entry_file() -> io::Result<PathBuf> {
    let dirs =
        directories::BaseDirs::new().ok_or_else(|| io::Error::other("missing user directory"))?;
    Ok(entry_path(
        FORMAT,
        dirs.home_dir(),
        dirs.config_dir(),
        identity::app_id(),
    ))
}

fn entry_path(format: Format, home: &Path, config: &Path, app_id: &str) -> PathBuf {
    match format {
        Format::Desktop => config.join("autostart").join(format!("{app_id}.desktop")),
        Format::LaunchAgent => home
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{app_id}.plist")),
    }
}

/// The program to start at login.
fn program() -> io::Result<String> {
    program_path(FORMAT, &std::env::current_exe()?, &|key| {
        std::env::var_os(key)
    })
}

fn program_path(
    format: Format,
    exe: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> io::Result<String> {
    let exe = match format {
        Format::Desktop => linux_program(exe, env),
        Format::LaunchAgent => {
            // A quarantined app runs from a random read-only copy.
            if exe
                .components()
                .any(|part| part.as_os_str() == "AppTranslocation")
            {
                return Err(io::Error::other(Refused::Temporary));
            }
            exe.to_path_buf()
        }
    };
    let program = exe
        .into_os_string()
        .into_string()
        .map_err(|_| io::Error::other("executable path is not valid Unicode"))?;
    // A desktop entry cannot name a program whose path has `=`, and systemd,
    // which starts autostart entries on GNOME and KDE, misreads a backslash.
    if program.chars().any(char::is_control)
        || (format == Format::Desktop && program.contains(['=', '\\']))
    {
        return Err(io::Error::other(
            "executable path cannot be written to a startup entry",
        ));
    }
    Ok(program)
}

/// Inside an AppImage the running file is on a temporary mount, so the image is
/// what to start. Programs started by another AppImage inherit its `APPIMAGE`,
/// hence the `APPDIR` test.
fn linux_program(exe: &Path, env: &dyn Fn(&str) -> Option<OsString>) -> PathBuf {
    let var = |key| {
        env(key)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let (Some(image), Some(mount)) = (var("APPIMAGE"), var("APPDIR"))
        && exe.starts_with(fs::canonicalize(&mount).unwrap_or(mount))
    {
        return image;
    }
    // Linux marks the path of a program that an update has since replaced.
    match exe
        .to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"))
    {
        Some(path) => PathBuf::from(path),
        None => exe.to_path_buf(),
    }
}

fn entry(format: Format, program: &str, arg: &str, name: &str, app_id: &str) -> String {
    match format {
        // `TryExec` makes the desktop ignore the entry once the program is gone.
        Format::Desktop => format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name={name}\n\
             Exec={}\n\
             TryExec={}\n\
             Icon={app_id}\n\
             Terminal=false\n\
             {OWNER_KEY}={app_id}\n",
            exec_value(program, arg),
            string_value(program),
        ),
        Format::LaunchAgent => format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{app_id}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{program}</string>
        <string>{arg}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>LimitLoadToSessionType</key>
    <string>Aqua</string>
    <key>ProcessType</key>
    <string>Interactive</string>
    <key>AssociatedBundleIdentifiers</key>
    <string>{app_id}</string>
    <key>{OWNER_KEY}</key>
    <string>{app_id}</string>
</dict>
</plist>
"#,
            program = xml_text(program),
        ),
    }
}

/// A desktop entry string: a backslash starts an escape.
fn string_value(text: &str) -> String {
    text.replace('\\', r"\\")
}

/// The `Exec` line: the program as one quoted argument, then `arg`. Quoting is
/// applied first and the string escape second, as the Desktop Entry
/// Specification reads them in the other order.
///
/// GLib looks for the program before it turns `%%` back into `%`, so a path
/// with `%` is started through `env`, whose own path has none.
fn exec_value(program: &str, arg: &str) -> String {
    let mut quoted = String::new();
    for c in program.chars() {
        match c {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
            // Not a field code.
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    let launcher = if program.contains('%') {
        "/usr/bin/env "
    } else {
        ""
    };
    format!("{launcher}\"{}\" {arg}", string_value(&quoted))
}

fn xml_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A property list without the white space between its tags.
fn compact(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    for (index, part) in xml.split('<').enumerate() {
        if index > 0 {
            out.push('<');
        }
        match part.split_once('>') {
            Some((tag, text)) if text.trim().is_empty() => {
                out.push_str(tag);
                out.push('>');
            }
            _ => out.push_str(part),
        }
    }
    out
}

/// The value of `key` in the `[Desktop Entry]` group.
fn desktop_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut main_group = false;
    for line in text.lines() {
        if line.starts_with('[') {
            main_group = line.trim_end() == "[Desktop Entry]";
        } else if main_group
            && let Some((name, value)) = line.split_once('=')
            && name.trim() == key
        {
            return Some(value.trim());
        }
    }
    None
}

fn read(format: Format, file: &Path, app_id: &str) -> io::Result<Existing> {
    let metadata = match fs::symlink_metadata(file) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Existing::Absent),
        Err(error) => return Err(error),
    };
    // A link or a folder is not something written here.
    if !metadata.is_file() || metadata.len() > MAX_ENTRY_BYTES {
        return Ok(Existing::Foreign);
    }
    let Ok(text) = String::from_utf8(fs::read(file)?) else {
        return Ok(Existing::Foreign);
    };
    let own = match format {
        Format::Desktop => desktop_value(&text, OWNER_KEY) == Some(app_id),
        Format::LaunchAgent => {
            compact(&text).contains(&format!("<key>{OWNER_KEY}</key><string>{app_id}</string>"))
        }
    };
    Ok(if own {
        Existing::Own(text)
    } else {
        Existing::Foreign
    })
}

/// The mode of an entry written here that starts `program` and was not
/// switched off with the desktop's own tools.
fn mode_at(
    format: Format,
    file: &Path,
    program: Option<&str>,
    app_id: &str,
) -> io::Result<LogonStart> {
    let Existing::Own(text) = read(format, file, app_id)? else {
        return Ok(LogonStart::Off);
    };
    let Some(program) = program else {
        return Ok(LogonStart::Off);
    };
    let plist = compact(&text);
    let disabled = match format {
        Format::Desktop => {
            desktop_value(&text, "Hidden") == Some("true")
                || desktop_value(&text, "X-GNOME-Autostart-enabled") == Some("false")
        }
        Format::LaunchAgent => plist.contains("<key>Disabled</key><true/>"),
    };
    let starts_with = |arg: &str| match format {
        Format::Desktop => desktop_value(&text, "Exec") == Some(&exec_value(program, arg)),
        Format::LaunchAgent => plist.contains(&format!(
            "<key>ProgramArguments</key><array><string>{}</string><string>{arg}</string></array>",
            xml_text(program)
        )),
    };
    Ok(if disabled {
        LogonStart::Off
    } else if starts_with(TRAY_ARG) {
        LogonStart::Tray
    } else if starts_with(MINIMIZED_ARG) {
        LogonStart::Minimized
    } else {
        LogonStart::Off
    })
}

/// Create or replace the entry, never one written by something else.
fn write_at(format: Format, file: &Path, text: &str, app_id: &str) -> io::Result<()> {
    let new = match read(format, file, app_id)? {
        Existing::Absent => true,
        Existing::Own(_) => false,
        Existing::Foreign => {
            return Err(io::Error::other(Refused::Foreign(file.to_path_buf())));
        }
    };
    let folder = file
        .parent()
        .ok_or_else(|| io::Error::other("startup entry without a folder"))?;
    fs::create_dir_all(folder)?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".autostart-")
        .tempfile_in(folder)?;
    temporary.write_all(text.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        temporary
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o644))?;
    }
    temporary.as_file().sync_all()?;
    let written = if new {
        temporary.persist_noclobber(file)
    } else {
        temporary.persist(file)
    };
    written.map(drop).map_err(|error| error.error)
}

/// Remove the entry if it was written here.
fn remove_at(format: Format, file: &Path, app_id: &str) -> io::Result<()> {
    match read(format, file, app_id)? {
        Existing::Own(_) => fs::remove_file(file),
        Existing::Absent | Existing::Foreign => Ok(()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const ID: &str = "org.example.app";
    const FORMATS: [Format; 2] = [Format::Desktop, Format::LaunchAgent];
    const PROGRAM: &str = r#"/opt/My Apps & <co>/it's 100% "$HOME" \ `x`/app-desktop"#;

    fn refused(result: io::Result<()>) -> Refused {
        let error = result.expect_err("refused");
        error
            .get_ref()
            .and_then(|error| error.downcast_ref::<Refused>())
            .expect("a refusal")
            .clone()
    }

    #[test]
    fn an_entry_is_written_read_back_and_removed() {
        for format in FORMATS {
            let home = tempfile::tempdir().unwrap();
            let file = entry_path(format, home.path(), &home.path().join("config"), ID);
            let mode = |program| mode_at(format, &file, Some(program), ID).unwrap();
            assert_eq!(mode(PROGRAM), LogonStart::Off);
            for (wanted, arg) in [
                (LogonStart::Minimized, MINIMIZED_ARG),
                (LogonStart::Tray, TRAY_ARG),
            ] {
                let text = entry(format, PROGRAM, arg, "App", ID);
                write_at(format, &file, &text, ID).unwrap();
                assert_eq!(fs::read_to_string(&file).unwrap(), text);
                assert_eq!(mode(PROGRAM), wanted);
                // Another copy's entry does not start this one.
                assert_eq!(mode("/usr/bin/app-desktop"), LogonStart::Off);
                assert_eq!(mode_at(format, &file, None, ID).unwrap(), LogonStart::Off);
            }
            let folder = file.parent().unwrap();
            assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
            remove_at(format, &file, ID).unwrap();
            assert!(!file.exists());
            remove_at(format, &file, ID).unwrap();
        }
    }

    #[test]
    fn an_entry_written_by_something_else_is_left_alone() {
        for format in FORMATS {
            let home = tempfile::tempdir().unwrap();
            let file = home.path().join("entry");
            let text = entry(format, PROGRAM, TRAY_ARG, "App", ID);
            // Without the mark, or with another application's.
            for foreign in [
                text.replace(OWNER_KEY, "X-Other"),
                entry(format, PROGRAM, TRAY_ARG, "App", "org.example.other"),
            ] {
                fs::write(&file, &foreign).unwrap();
                assert_eq!(
                    mode_at(format, &file, Some(PROGRAM), ID).unwrap(),
                    LogonStart::Off
                );
                assert_eq!(
                    refused(write_at(format, &file, &text, ID)),
                    Refused::Foreign(file.clone())
                );
                remove_at(format, &file, ID).unwrap();
                assert_eq!(fs::read_to_string(&file).unwrap(), foreign);
            }
            fs::remove_file(&file).unwrap();
            fs::create_dir(&file).unwrap();
            assert_eq!(
                refused(write_at(format, &file, &text, ID)),
                Refused::Foreign(file.clone())
            );
            remove_at(format, &file, ID).unwrap();
            assert!(file.is_dir());
        }
    }

    #[test]
    fn an_entry_switched_off_by_the_desktop_reads_as_off() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("entry");
        let desktop = entry(Format::Desktop, PROGRAM, TRAY_ARG, "App", ID);
        let agent = entry(Format::LaunchAgent, PROGRAM, TRAY_ARG, "App", ID);
        for (format, text) in [
            (Format::Desktop, format!("{desktop}Hidden=true\n")),
            (
                Format::Desktop,
                format!("{desktop}X-GNOME-Autostart-enabled=false\n"),
            ),
            (
                Format::LaunchAgent,
                agent.replace("<dict>", "<dict>\n  <key>Disabled</key>\n  <true/>"),
            ),
        ] {
            fs::write(&file, text).unwrap();
            assert_eq!(
                mode_at(format, &file, Some(PROGRAM), ID).unwrap(),
                LogonStart::Off
            );
        }
    }

    #[test]
    fn program_paths_are_quoted_and_escaped() {
        assert_eq!(
            exec_value(r#"/a b/100%/"$x" \ `y`"#, TRAY_ARG),
            r#"/usr/bin/env "/a b/100%%/\\"\\$x\\" \\\\ \\`y\\`" --sign-in-tray"#
        );
        assert_eq!(
            exec_value("/a b/app", TRAY_ARG),
            r#""/a b/app" --sign-in-tray"#
        );
        assert_eq!(string_value(r"/a\b"), r"/a\\b");
        let agent = entry(Format::LaunchAgent, "/A & <B>/app", TRAY_ARG, "App", ID);
        assert!(agent.contains("<string>/A &amp; &lt;B&gt;/app</string>"));
    }

    #[test]
    fn the_program_is_the_one_that_survives_a_restart() {
        let env = |key: &str| match key {
            "APPIMAGE" => Some(OsString::from("/home/u/Apps/app.AppImage")),
            "APPDIR" => Some(OsString::from("/tmp/.mount_app")),
            _ => None,
        };
        let none = |_: &str| None;
        let path = |format, exe: &str, env: &dyn Fn(&str) -> Option<OsString>| {
            program_path(format, Path::new(exe), env)
        };
        assert_eq!(
            path(Format::Desktop, "/tmp/.mount_app/usr/bin/app", &env).unwrap(),
            "/home/u/Apps/app.AppImage"
        );
        // `APPIMAGE` inherited from an unrelated image.
        assert_eq!(
            path(Format::Desktop, "/usr/bin/app", &env).unwrap(),
            "/usr/bin/app"
        );
        assert_eq!(
            path(Format::Desktop, "/usr/bin/app (deleted)", &none).unwrap(),
            "/usr/bin/app"
        );
        for unwritable in ["/a=b/app", "/a\\b/app", "/a\nb/app"] {
            assert!(path(Format::Desktop, unwritable, &none).is_err());
        }
        let translocated = "/private/var/folders/x/AppTranslocation/1/d/App.app/Contents/MacOS/app";
        assert_eq!(
            refused(path(Format::LaunchAgent, translocated, &none).map(drop)),
            Refused::Temporary
        );
        let installed = "/Applications/App.app/Contents/MacOS/app";
        assert_eq!(
            path(Format::LaunchAgent, installed, &none).unwrap(),
            installed
        );
    }

    #[test]
    fn each_system_has_its_own_folder() {
        let (home, config) = (Path::new("/home/u"), Path::new("/home/u/cfg"));
        assert_eq!(
            entry_path(Format::Desktop, home, config, ID),
            config.join("autostart").join("org.example.app.desktop")
        );
        assert_eq!(
            entry_path(Format::LaunchAgent, home, config, ID),
            Path::new("/home/u/Library/LaunchAgents/org.example.app.plist")
        );
    }
}
