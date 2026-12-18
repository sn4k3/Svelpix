//! Apply a verified download.
//!
//! - Windows MSI: a helper script waits for this process to exit, runs
//!   `msiexec /passive` (per-user, no administrator prompt) and starts the
//!   new version.
//! - Windows portable ZIP: the helper extracts the archive, backs up the
//!   folder, copies the new files over it and restores the backup on failure.
//! - AppImage: the new file replaces the old one by rename in the same folder.
//! - deb / rpm / pacman: the system package tool runs through `pkexec`.
//! - macOS: the DMG is mounted read-only and the `.app` is swapped (with an
//!   administrator prompt only when the folder is not writable).
//!
//! Every path then restarts the application once this process has exited.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use crate::download::work_prefix;
use crate::{Downloaded, Error, InstallKind};

/// What the caller must do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    /// The update is installed; the new version starts once this process
    /// exits (if a relaunch was requested). Exit soon.
    Finished,
    /// The installer starts when this process exits. Exit now.
    AfterExit,
}

/// Install `downloaded` for `kind`, then start `relaunch` (the new version
/// of this program) once the current process has exited. `None` skips the
/// restart (command line).
pub fn install(
    downloaded: &Downloaded,
    kind: &InstallKind,
    relaunch: Option<&Path>,
) -> Result<Installed, Error> {
    match kind {
        InstallKind::WindowsMsi => {
            let script = windows_msi_script(
                std::process::id(),
                &downloaded.path,
                &downloaded.dir,
                relaunch,
            )?;
            run_windows_script(&downloaded.dir, &script)?;
            Ok(Installed::AfterExit)
        }
        InstallKind::WindowsPortable { dir } => {
            ensure_writable(dir)?;
            let script = windows_portable_script(
                std::process::id(),
                &downloaded.path,
                &downloaded.dir,
                dir,
                relaunch,
            )?;
            run_windows_script(&downloaded.dir, &script)?;
            Ok(Installed::AfterExit)
        }
        InstallKind::AppImage { path } => {
            replace_appimage(&downloaded.path, path)?;
            relaunch_after_exit(relaunch.map(|_| path.as_path()), false)?;
            Ok(Installed::Finished)
        }
        InstallKind::Deb | InstallKind::Rpm | InstallKind::Pacman => {
            let mut command = package_command(kind, &downloaded.path)?;
            let status = command.status()?;
            if !status.success() {
                return Err(Error::InstallFailed(match status.code() {
                    Some(126 | 127) => "the administrator prompt was cancelled or refused".into(),
                    Some(c) => format!("exit code {c}"),
                    None => "terminated".into(),
                }));
            }
            relaunch_after_exit(relaunch, false)?;
            Ok(Installed::Finished)
        }
        InstallKind::MacApp { bundle } => {
            swap_mac_bundle(downloaded, bundle)?;
            relaunch_after_exit(relaunch.map(|_| bundle.as_path()), true)?;
            Ok(Installed::Finished)
        }
        InstallKind::Unmanaged => Err(Error::Unsupported("unknown installation")),
    }
}

/// Remove update folders left by earlier runs (older than a day).
pub fn cleanup_stale() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    let prefix = work_prefix();
    let day = Duration::from_secs(24 * 60 * 60);
    for entry in entries.flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| {
            SystemTime::now()
                .duration_since(t)
                .is_ok_and(|age| age > day)
        });
        let ours = entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(&prefix));
        if ours && old && entry.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn ensure_writable(dir: &Path) -> Result<(), Error> {
    tempfile::Builder::new()
        .prefix(".update-check-")
        .tempfile_in(dir)
        .map(drop)
        .map_err(|_| Error::NotWritable(dir.to_path_buf()))
}

// --- Windows ---------------------------------------------------------------

/// Paths go into a batch file between double quotes, so they must not hold
/// characters that cmd.exe would still interpret there.
fn cmd_path(p: &Path) -> Result<String, Error> {
    let s = p.to_string_lossy().trim_end_matches('\\').to_owned();
    if s.is_empty() || s.contains(['"', '%', '\r', '\n']) || s.chars().any(char::is_control) {
        return Err(Error::Unsupported("path not usable in the update script"));
    }
    Ok(s)
}

/// `C:`, `\\` or `\\\\server\\share` after trailing separators are trimmed.
fn is_drive_root(path: &str) -> bool {
    let bytes = path.as_bytes();
    let drive = bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    let share = path
        .strip_prefix("\\\\")
        .is_some_and(|rest| rest.split('\\').filter(|p| !p.is_empty()).count() <= 2);
    drive || share || path.is_empty() || path == "\\"
}

const CMD_HEADER: &str = "@echo off\r\nsetlocal DisableDelayedExpansion\r\n";

fn cmd_wait(pid: u32) -> String {
    // `ping` sleeps without a console input (`timeout` needs one).
    format!(
        ":wait\r\ntasklist /NH /FI \"PID eq {pid}\" 2>NUL | find \" {pid} \" >NUL\r\n\
         if not errorlevel 1 (\r\n  ping -n 2 127.0.0.1 >NUL\r\n  goto wait\r\n)\r\n"
    )
}

fn cmd_relaunch(relaunch: Option<&Path>) -> Result<String, Error> {
    Ok(match relaunch {
        Some(exe) => {
            let exe = cmd_path(exe)?;
            format!("if exist \"{exe}\" start \"\" \"{exe}\"\r\n")
        }
        None => String::new(),
    })
}

pub(crate) fn windows_msi_script(
    pid: u32,
    msi: &Path,
    work: &Path,
    relaunch: Option<&Path>,
) -> Result<String, Error> {
    let msi = cmd_path(msi)?;
    let work = cmd_path(work)?;
    let log = format!("{work}\\msiexec.log");
    Ok(format!(
        "{CMD_HEADER}{wait}\
         msiexec /i \"{msi}\" /passive /norestart /l*v \"{log}\"\r\n\
         echo %ERRORLEVEL%> \"{work}\\result.txt\"\r\n\
         {relaunch}exit /b 0\r\n",
        wait = cmd_wait(pid),
        relaunch = cmd_relaunch(relaunch)?,
    ))
}

pub(crate) fn windows_portable_script(
    pid: u32,
    zip: &Path,
    work: &Path,
    app: &Path,
    relaunch: Option<&Path>,
) -> Result<String, Error> {
    // Windows paths are handled as text, so the script is the same whatever
    // platform builds it (and the tests mean the same everywhere).
    let zip = cmd_path(zip)?;
    let app = cmd_path(app)?;
    if is_drive_root(&app) {
        return Err(Error::Unsupported("portable copy in a drive root"));
    }
    let work = cmd_path(work)?;
    let new = format!("{work}\\new");
    let old = format!("{work}\\old");
    let result = format!("{work}\\result.txt");
    let copy = "/E /R:10 /W:1 /NFL /NDL /NJH /NJS /NP >NUL";
    Ok(format!(
        "{CMD_HEADER}{wait}\
         mkdir \"{new}\" || goto failed\r\n\
         tar -xf \"{zip}\" -C \"{new}\" || goto failed\r\n\
         robocopy \"{app}\" \"{old}\" {copy}\r\n\
         if errorlevel 8 goto failed\r\n\
         robocopy \"{new}\" \"{app}\" {copy}\r\n\
         if errorlevel 8 goto rollback\r\n\
         echo 0> \"{result}\"\r\n\
         goto run\r\n\
         :rollback\r\n\
         robocopy \"{old}\" \"{app}\" {copy}\r\n\
         :failed\r\n\
         echo 1> \"{result}\"\r\n\
         :run\r\n\
         {relaunch}exit /b 0\r\n",
        wait = cmd_wait(pid),
        relaunch = cmd_relaunch(relaunch)?,
    ))
}

#[cfg(windows)]
fn run_windows_script(work: &Path, script: &str) -> Result<(), Error> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    let path = work.join("update.cmd");
    std::fs::write(&path, script)?;
    let path = cmd_path(&path)?;
    Command::new("cmd.exe")
        .raw_arg(format!("/d /c \"\"{path}\"\""))
        .current_dir(work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
        .spawn()?;
    Ok(())
}

#[cfg(not(windows))]
fn run_windows_script(_work: &Path, _script: &str) -> Result<(), Error> {
    Err(Error::Unsupported("Windows installer on another system"))
}

// --- Linux and macOS ---------------------------------------------------------

/// Start `target` once this process has exited (single-instance apps would
/// otherwise hand the launch to the old process). `open` starts macOS bundles.
fn relaunch_after_exit(target: Option<&Path>, bundle: bool) -> Result<(), Error> {
    let Some(target) = target else {
        return Ok(());
    };
    let launch = if bundle {
        "open -n \"$2\""
    } else {
        "exec \"$2\""
    };
    Command::new("/bin/sh")
        .arg("-c")
        .arg(format!(
            "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; {launch}"
        ))
        .arg("sh")
        .arg(std::process::id().to_string())
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

fn replace_appimage(new: &Path, target: &Path) -> Result<(), Error> {
    let dir = target
        .parent()
        .ok_or(Error::Unsupported("AppImage without a folder"))?;
    let staged = tempfile::Builder::new()
        .prefix(".update-")
        .tempfile_in(dir)
        .map_err(|_| Error::NotWritable(dir.to_path_buf()))?;
    std::fs::copy(new, staged.path())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(staged.path(), std::fs::Permissions::from_mode(0o755))?;
    }
    staged.persist(target).map_err(|e| Error::Io(e.error))?;
    Ok(())
}

fn find_in_path(program: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join(program))
            .find(|p| p.is_file())
    })
}

pub(crate) fn package_command(kind: &InstallKind, file: &Path) -> Result<Command, Error> {
    package_command_with(kind, file, &|p| find_in_path(p).is_some())
}

fn package_command_with(
    kind: &InstallKind,
    file: &Path,
    have: &dyn Fn(&str) -> bool,
) -> Result<Command, Error> {
    if !have("pkexec") {
        return Err(Error::NoElevation);
    }
    let mut c = Command::new("pkexec");
    match kind {
        InstallKind::Deb if have("apt-get") => {
            c.args([
                "env",
                "DEBIAN_FRONTEND=noninteractive",
                "apt-get",
                "install",
                "-y",
            ]);
        }
        InstallKind::Deb => {
            c.args(["dpkg", "-i"]);
        }
        InstallKind::Rpm if have("dnf") => {
            c.args(["dnf", "install", "-y"]);
        }
        InstallKind::Rpm if have("zypper") => {
            c.args([
                "zypper",
                "--non-interactive",
                "install",
                "--allow-unsigned-rpm",
            ]);
        }
        InstallKind::Rpm => {
            c.args(["rpm", "-U"]);
        }
        InstallKind::Pacman => {
            c.args(["pacman", "-U", "--noconfirm"]);
        }
        _ => return Err(Error::Unsupported("not a system package")),
    }
    // apt-get needs a path (not a bare name) to install a local file.
    c.arg(file).stdin(Stdio::null());
    Ok(c)
}

/// Mount the DMG, copy its single `.app` next to `bundle`, then swap them
/// with rollback. Runs with an administrator prompt only when the folder is
/// not writable.
fn swap_mac_bundle(downloaded: &Downloaded, bundle: &Path) -> Result<(), Error> {
    let parent = bundle
        .parent()
        .ok_or(Error::Unsupported("application bundle without a folder"))?;
    let script = downloaded.dir.join("swap.sh");
    std::fs::write(&script, MAC_SWAP_SCRIPT)?;
    let mount = downloaded.dir.join("mnt");
    let args = [
        script.as_path(),
        downloaded.path.as_path(),
        bundle,
        mount.as_path(),
    ];
    let status = if ensure_writable(parent).is_ok() {
        Command::new("/bin/sh")
            .args(args)
            .stdin(Stdio::null())
            .status()?
    } else {
        Command::new("osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "do shell script \"/bin/sh \" & quoted form of item 1 of argv & \" \" & quoted form of item 2 of argv & \" \" & quoted form of item 3 of argv & \" \" & quoted form of item 4 of argv with administrator privileges",
                "-e",
                "end run",
            ])
            .args(args)
            .stdin(Stdio::null())
            .status()?
    };
    if status.success() {
        Ok(())
    } else {
        Err(Error::InstallFailed(format!(
            "bundle swap exited with {status}"
        )))
    }
}

/// `$1` DMG, `$2` current bundle, `$3` empty mount point.
const MAC_SWAP_SCRIPT: &str = r#"#!/bin/sh
set -u
dmg=$1; bundle=$2; mnt=$3
parent=$(dirname "$bundle"); name=$(basename "$bundle")
new="$parent/.$name.update-new"; old="$parent/.$name.update-old"
mkdir -p "$mnt" || exit 1
hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$mnt" "$dmg" >/dev/null || exit 1
count=$(find "$mnt" -maxdepth 1 -name '*.app' | wc -l | tr -d ' ')
app=$(find "$mnt" -maxdepth 1 -name '*.app' | head -n 1)
if [ "$count" != 1 ]; then hdiutil detach "$mnt" -quiet; exit 1; fi
rm -rf "$new" "$old"
if ! ditto "$app" "$new"; then rm -rf "$new"; hdiutil detach "$mnt" -quiet; exit 1; fi
hdiutil detach "$mnt" -quiet
if ! mv "$bundle" "$old"; then rm -rf "$new"; exit 1; fi
if ! mv "$new" "$bundle"; then mv "$old" "$bundle"; rm -rf "$new"; exit 1; fi
rm -rf "$old"
exit 0
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msi_script_waits_installs_and_restarts() {
        let s = windows_msi_script(
            4242,
            Path::new(r"C:\T\svelpix-update-1\svelpix.msi"),
            Path::new(r"C:\T\svelpix-update-1"),
            Some(Path::new(
                r"C:\Users\A & B\AppData\Local\Programs\svelpix\svelpix-desktop.exe",
            )),
        )
        .expect("script");
        assert!(s.contains("PID eq 4242"));
        assert!(
            s.contains(r#"msiexec /i "C:\T\svelpix-update-1\svelpix.msi" /passive /norestart"#)
        );
        assert!(s.contains(
            r#"start "" "C:\Users\A & B\AppData\Local\Programs\svelpix\svelpix-desktop.exe""#
        ));
        assert!(s.find("msiexec").expect("installs") > s.find(":wait").expect("waits"));
        let quiet = windows_msi_script(1, Path::new(r"C:\a.msi"), Path::new(r"C:\T"), None)
            .expect("script");
        assert!(!quiet.contains("start \"\""));
    }

    #[test]
    fn portable_script_backs_up_and_rolls_back() {
        let s = windows_portable_script(
            7,
            Path::new(r"C:\T\w\svelpix.zip"),
            Path::new(r"C:\T\w"),
            Path::new(r"D:\Tools\svelpix\"),
            Some(Path::new(r"D:\Tools\svelpix\svelpix-desktop.exe")),
        )
        .expect("script");
        let backup = s
            .find(r#"robocopy "D:\Tools\svelpix" "C:\T\w\old""#)
            .expect("backup");
        let copy = s
            .find(r#"robocopy "C:\T\w\new" "D:\Tools\svelpix""#)
            .expect("copy");
        let restore = s
            .find(r#"robocopy "C:\T\w\old" "D:\Tools\svelpix""#)
            .expect("rollback");
        assert!(backup < copy && copy < restore);
        assert!(s.contains(r#"tar -xf "C:\T\w\svelpix.zip" -C "C:\T\w\new""#));
        assert!(
            windows_portable_script(7, Path::new("a"), Path::new("b"), Path::new(r"D:\"), None)
                .is_err()
        );
    }

    #[test]
    fn unsafe_paths_never_reach_a_script() {
        for bad in [r#"C:\a"b\x.msi"#, r"C:\100%\x.msi", "C:\\a\nb\\x.msi"] {
            assert!(
                windows_msi_script(1, Path::new(bad), Path::new(r"C:\T"), None).is_err(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn portable_copy_in_a_drive_root_is_refused() {
        let zip = Path::new(r"C:\T\x.zip");
        let work = Path::new(r"C:\T\w");
        for root in [r"D:\", "D:", r"\\server\share\", r"\\server"] {
            assert!(
                windows_portable_script(1, zip, work, Path::new(root), None).is_err(),
                "{root:?}"
            );
        }
        for app in [r"D:\Tools", r"\\server\share\svelpix"] {
            assert!(
                windows_portable_script(1, zip, work, Path::new(app), None).is_ok(),
                "{app:?}"
            );
        }
    }

    #[test]
    fn system_packages_use_the_native_tool_through_pkexec() {
        let args = |kind: InstallKind, have: &[&str]| -> Result<Vec<String>, Error> {
            let c = package_command_with(&kind, Path::new("/tmp/x/pkg"), &|p| have.contains(&p))?;
            Ok(std::iter::once(c.get_program())
                .chain(c.get_args())
                .map(|a| a.to_string_lossy().into_owned())
                .collect())
        };
        assert_eq!(
            args(InstallKind::Deb, &["pkexec", "apt-get"])
                .expect("deb")
                .join(" "),
            "pkexec env DEBIAN_FRONTEND=noninteractive apt-get install -y /tmp/x/pkg"
        );
        assert_eq!(
            args(InstallKind::Rpm, &["pkexec", "dnf"])
                .expect("rpm")
                .join(" "),
            "pkexec dnf install -y /tmp/x/pkg"
        );
        assert_eq!(
            args(InstallKind::Rpm, &["pkexec"]).expect("rpm").join(" "),
            "pkexec rpm -U /tmp/x/pkg"
        );
        assert_eq!(
            args(InstallKind::Pacman, &["pkexec"])
                .expect("pacman")
                .join(" "),
            "pkexec pacman -U --noconfirm /tmp/x/pkg"
        );
        assert!(matches!(
            args(InstallKind::Deb, &["apt-get"]),
            Err(Error::NoElevation)
        ));
        assert!(args(InstallKind::WindowsMsi, &["pkexec"]).is_err());
    }
}
