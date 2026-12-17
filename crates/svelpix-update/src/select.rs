//! Which releases are newer, how this copy was installed, and which release
//! file updates it. File names follow the packaging scripts
//! (`scripts/package-portable.ps1`, `package-msi.ps1`, `package-unix.py`).
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use semver::Version;

use crate::{Asset, Release};

/// CPU architecture of the running program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X64,
    Arm64,
}

impl Arch {
    pub fn current() -> Option<Self> {
        match std::env::consts::ARCH {
            "x86_64" => Some(Self::X64),
            "aarch64" => Some(Self::Arm64),
            _ => None,
        }
    }

    fn windows(self) -> &'static str {
        match self {
            Self::X64 => "x64",
            Self::Arm64 => "arm64",
        }
    }

    fn gnu(self) -> &'static str {
        match self {
            Self::X64 => "x86_64",
            Self::Arm64 => "aarch64",
        }
    }

    fn debian(self) -> &'static str {
        match self {
            Self::X64 => "amd64",
            Self::Arm64 => "arm64",
        }
    }

    fn macos(self) -> &'static str {
        match self {
            Self::X64 => "x86_64",
            Self::Arm64 => "arm64",
        }
    }
}

/// How the running copy was installed, which decides the update file and
/// the way it is applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallKind {
    /// Per-user MSI under `%LOCALAPPDATA%\Programs\<slug>`.
    WindowsMsi,
    /// Portable ZIP extracted to `dir`.
    WindowsPortable {
        dir: PathBuf,
    },
    /// Linux AppImage at `path` (`$APPIMAGE`).
    AppImage {
        path: PathBuf,
    },
    Deb,
    Rpm,
    Pacman,
    /// macOS application bundle.
    MacApp {
        bundle: PathBuf,
    },
    /// Built from source or an unknown layout: only notify.
    Unmanaged,
}

impl InstallKind {
    /// Detect the installation of the running executable.
    pub fn detect(slug: &str) -> Self {
        let Ok(exe) = std::env::current_exe() else {
            return Self::Unmanaged;
        };
        let exe = exe.canonicalize().unwrap_or(exe);
        detect_with(
            std::env::consts::OS,
            slug,
            &exe,
            &|key| std::env::var_os(key),
            &|manager| owned_by(manager, slug),
        )
    }

    /// Short label for logs and the About information.
    pub fn label(&self) -> &'static str {
        match self {
            Self::WindowsMsi => "msi",
            Self::WindowsPortable { .. } => "portable",
            Self::AppImage { .. } => "appimage",
            Self::Deb => "deb",
            Self::Rpm => "rpm",
            Self::Pacman => "pacman",
            Self::MacApp { .. } => "app",
            Self::Unmanaged => "unmanaged",
        }
    }
}

/// Package manager that may own `/usr/bin/<slug>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Manager {
    Dpkg,
    Pacman,
    Rpm,
}

fn owned_by(manager: Manager, slug: &str) -> bool {
    match manager {
        Manager::Dpkg => Path::new("/var/lib/dpkg/info")
            .join(format!("{slug}.list"))
            .is_file(),
        Manager::Pacman => std::fs::read_dir("/var/lib/pacman/local").is_ok_and(|entries| {
            entries.flatten().any(|e| {
                e.file_name()
                    .to_str()
                    .and_then(|n| n.strip_prefix(slug))
                    .and_then(|rest| rest.strip_prefix('-'))
                    .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
            })
        }),
        Manager::Rpm => std::process::Command::new("rpm")
            .args(["-q", "--quiet", slug])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success()),
    }
}

pub(crate) fn detect_with(
    os: &str,
    slug: &str,
    exe: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
    owned: &dyn Fn(Manager) -> bool,
) -> InstallKind {
    let Some(dir) = exe.parent() else {
        return InstallKind::Unmanaged;
    };
    match os {
        "windows" => {
            let msi_dir = env("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Programs").join(slug));
            let same = |a: &Path, b: &Path| {
                a.to_string_lossy().trim_end_matches('\\').to_lowercase()
                    == b.to_string_lossy().trim_end_matches('\\').to_lowercase()
            };
            let dir = strip_verbatim(dir);
            if msi_dir.is_some_and(|m| same(&dir, &m)) {
                InstallKind::WindowsMsi
            } else {
                InstallKind::WindowsPortable { dir }
            }
        }
        "linux" => {
            if let Some(path) = env("APPIMAGE").filter(|p| !p.is_empty()) {
                return InstallKind::AppImage {
                    path: PathBuf::from(path),
                };
            }
            if dir != Path::new("/usr/bin") {
                InstallKind::Unmanaged
            } else if owned(Manager::Dpkg) {
                InstallKind::Deb
            } else if owned(Manager::Pacman) {
                InstallKind::Pacman
            } else if owned(Manager::Rpm) {
                InstallKind::Rpm
            } else {
                InstallKind::Unmanaged
            }
        }
        "macos" => {
            // <bundle>.app/Contents/MacOS/<exe>
            let bundle = dir.parent().and_then(Path::parent);
            match bundle {
                Some(b)
                    if dir.ends_with("Contents/MacOS")
                        && b.extension().is_some_and(|e| e == "app") =>
                {
                    InstallKind::MacApp {
                        bundle: b.to_path_buf(),
                    }
                }
                _ => InstallKind::Unmanaged,
            }
        }
        _ => InstallKind::Unmanaged,
    }
}

/// `canonicalize` on Windows returns `\\?\C:\...`; scripts and comparisons
/// want the plain form.
fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

/// Releases newer than `current`, newest first. Prereleases count only when
/// `prereleases` is set.
pub fn newer_releases(releases: &[Release], current: &Version, prereleases: bool) -> Vec<Release> {
    let mut newer: Vec<Release> = releases
        .iter()
        .filter(|r| prereleases || (!r.prerelease && r.version.pre.is_empty()))
        .filter(|r| &r.version > current)
        .cloned()
        .collect();
    newer.sort_by(|a, b| b.version.cmp(&a.version));
    newer
}

/// The release file for this installation, or `None` when the release has
/// none (or the installation cannot be updated).
pub fn select_asset<'a>(
    release: &'a Release,
    slug: &str,
    kind: &InstallKind,
    arch: Arch,
) -> Option<&'a Asset> {
    let v = release.version.to_string();
    let matches = |name: &str| -> bool {
        match kind {
            InstallKind::WindowsMsi => {
                name.starts_with(&format!("{slug}-{v}-windows-{}", arch.windows()))
                    && name.ends_with(".msi")
            }
            InstallKind::WindowsPortable { .. } => {
                name.starts_with(&format!("{slug}-{v}-windows-{}", arch.windows()))
                    && name.ends_with(".zip")
            }
            InstallKind::Deb => {
                name.starts_with(&format!("{slug}_{v}-"))
                    && name.ends_with(&format!("_{}.deb", arch.debian()))
            }
            InstallKind::Rpm => {
                name.starts_with(&format!("{slug}-{v}-"))
                    && name.ends_with(&format!(".{}.rpm", arch.gnu()))
            }
            InstallKind::Pacman => {
                name.starts_with(&format!("{slug}-{v}-"))
                    && name.ends_with(&format!("-{}.pkg.tar.zst", arch.gnu()))
            }
            InstallKind::AppImage { .. } => name == format!("{slug}-{v}-{}.AppImage", arch.gnu()),
            InstallKind::MacApp { .. } => name == format!("{slug}-{v}-macos-{}.dmg", arch.macos()),
            InstallKind::Unmanaged => false,
        }
    };
    // Separators would let a name escape the download folder.
    release
        .assets
        .iter()
        .find(|a| !a.name.contains(['/', '\\']) && !a.name.starts_with('.') && matches(&a.name))
}

/// The `<asset>.sha256` file published next to `asset`, if any.
pub fn checksum_asset<'a>(release: &'a Release, asset: &Asset) -> Option<&'a Asset> {
    let name = format!("{}.sha256", asset.name);
    release.assets.iter().find(|a| a.name == name)
}

/// Release notes of every release in `newer` (newest first), as Markdown.
pub fn changelog(newer: &[Release]) -> String {
    newer
        .iter()
        .map(|r| {
            let notes = r.notes.trim();
            if notes.is_empty() {
                format!("## {}", r.name)
            } else {
                format!("## {}\n\n{notes}", r.name)
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(v: &str, pre: bool, assets: &[&str]) -> Release {
        Release {
            version: Version::parse(v).expect("version"),
            tag: format!("v{v}"),
            name: format!("v{v}"),
            notes: format!("Notes {v}"),
            url: String::new(),
            prerelease: pre,
            published_at: None,
            assets: assets
                .iter()
                .map(|n| Asset {
                    name: (*n).to_owned(),
                    url: format!("https://example.invalid/{n}"),
                    size: 1,
                    digest: None,
                })
                .collect(),
        }
    }

    #[test]
    fn only_newer_stable_releases_count_unless_prereleases_are_wanted() {
        let all = [
            release("0.1.0", false, &[]),
            release("0.3.0-beta.1", true, &[]),
            release("0.2.0", false, &[]),
            release("0.2.1", false, &[]),
        ];
        let current = Version::new(0, 1, 0);
        let stable: Vec<_> = newer_releases(&all, &current, false)
            .into_iter()
            .map(|r| r.version.to_string())
            .collect();
        assert_eq!(stable, ["0.2.1", "0.2.0"]);
        let with_pre = newer_releases(&all, &current, true);
        assert_eq!(with_pre[0].version.to_string(), "0.3.0-beta.1");
        assert!(newer_releases(&all, &Version::new(0, 2, 1), false).is_empty());
    }

    #[test]
    fn each_installation_gets_its_own_file() {
        let r = release(
            "1.2.3",
            false,
            &[
                "svelpix-1.2.3-windows-x64-unsigned.msi",
                "svelpix-1.2.3-windows-arm64-unsigned.msi",
                "svelpix-1.2.3-windows-x64-unsigned.zip",
                "svelpix-1.2.3-windows-arm64-unsigned.zip",
                "svelpix_1.2.3-1_amd64.deb",
                "svelpix_1.2.3-1_arm64.deb",
                "svelpix-1.2.3-1.x86_64.rpm",
                "svelpix-1.2.3-1-aarch64.pkg.tar.zst",
                "svelpix-1.2.3-x86_64.AppImage",
                "svelpix-1.2.3-macos-arm64.dmg",
                "svelpix-1.2.3-macos-x86_64.dmg",
            ],
        );
        let pick = |kind: InstallKind, arch| {
            select_asset(&r, "svelpix", &kind, arch).map(|a| a.name.as_str())
        };
        assert_eq!(
            pick(InstallKind::WindowsMsi, Arch::Arm64),
            Some("svelpix-1.2.3-windows-arm64-unsigned.msi")
        );
        assert_eq!(
            pick(
                InstallKind::WindowsPortable {
                    dir: PathBuf::new()
                },
                Arch::X64
            ),
            Some("svelpix-1.2.3-windows-x64-unsigned.zip")
        );
        assert_eq!(
            pick(InstallKind::Deb, Arch::Arm64),
            Some("svelpix_1.2.3-1_arm64.deb")
        );
        assert_eq!(
            pick(InstallKind::Rpm, Arch::X64),
            Some("svelpix-1.2.3-1.x86_64.rpm")
        );
        assert_eq!(pick(InstallKind::Rpm, Arch::Arm64), None);
        assert_eq!(
            pick(InstallKind::Pacman, Arch::Arm64),
            Some("svelpix-1.2.3-1-aarch64.pkg.tar.zst")
        );
        assert_eq!(
            pick(
                InstallKind::AppImage {
                    path: PathBuf::new()
                },
                Arch::X64
            ),
            Some("svelpix-1.2.3-x86_64.AppImage")
        );
        assert_eq!(
            pick(
                InstallKind::MacApp {
                    bundle: PathBuf::new()
                },
                Arch::X64
            ),
            Some("svelpix-1.2.3-macos-x86_64.dmg")
        );
        assert_eq!(pick(InstallKind::Unmanaged, Arch::X64), None);
    }

    #[test]
    fn names_with_separators_are_never_selected() {
        let r = release(
            "1.0.0",
            false,
            &[
                "../svelpix-1.0.0-windows-x64.msi",
                "a/svelpix-1.0.0-windows-x64.msi",
            ],
        );
        assert!(select_asset(&r, "svelpix", &InstallKind::WindowsMsi, Arch::X64).is_none());
    }

    #[test]
    fn checksum_files_and_changelog() {
        let r = release(
            "1.0.0",
            false,
            &[
                "svelpix_1.0.0-1_amd64.deb",
                "svelpix_1.0.0-1_amd64.deb.sha256",
            ],
        );
        let deb = select_asset(&r, "svelpix", &InstallKind::Deb, Arch::X64).expect("deb");
        assert_eq!(
            checksum_asset(&r, deb).map(|a| a.name.as_str()),
            Some("svelpix_1.0.0-1_amd64.deb.sha256")
        );
        let log = changelog(&[release("1.1.0", false, &[]), r]);
        assert!(log.starts_with("## v1.1.0\n\nNotes 1.1.0\n\n## v1.0.0"));
    }

    #[test]
    fn installations_are_recognized() {
        let none = |_: &str| None;
        let no = |_: Manager| false;
        #[cfg(windows)]
        {
            let windows_env = |k: &str| {
                (k == "LOCALAPPDATA").then(|| OsString::from(r"C:\Users\u\AppData\Local"))
            };
            assert_eq!(
                detect_with(
                    "windows",
                    "svelpix",
                    Path::new(r"\\?\C:\Users\u\AppData\Local\Programs\Svelpix\svelpix-desktop.exe"),
                    &windows_env,
                    &no
                ),
                InstallKind::WindowsMsi
            );
            assert_eq!(
                detect_with(
                    "windows",
                    "svelpix",
                    Path::new(r"D:\Tools\svelpix\svelpix.exe"),
                    &windows_env,
                    &no
                ),
                InstallKind::WindowsPortable {
                    dir: PathBuf::from(r"D:\Tools\svelpix")
                }
            );
        }
        let appimage =
            |k: &str| (k == "APPIMAGE").then(|| OsString::from("/home/u/svelpix.AppImage"));
        assert_eq!(
            detect_with(
                "linux",
                "svelpix",
                Path::new("/tmp/.mount_x/usr/bin/svelpix-desktop"),
                &appimage,
                &no
            ),
            InstallKind::AppImage {
                path: PathBuf::from("/home/u/svelpix.AppImage")
            }
        );
        let exe = Path::new("/usr/bin/svelpix-desktop");
        assert_eq!(
            detect_with("linux", "svelpix", exe, &none, &|m| m == Manager::Rpm),
            InstallKind::Rpm
        );
        assert_eq!(
            detect_with("linux", "svelpix", exe, &none, &|m| m == Manager::Dpkg),
            InstallKind::Deb
        );
        assert_eq!(
            detect_with("linux", "svelpix", exe, &none, &no),
            InstallKind::Unmanaged
        );
        assert_eq!(
            detect_with(
                "linux",
                "svelpix",
                Path::new("/home/u/src/target/release/svelpix"),
                &none,
                &|_| true
            ),
            InstallKind::Unmanaged
        );
        assert_eq!(
            detect_with(
                "macos",
                "svelpix",
                Path::new("/Applications/Svelpix.app/Contents/MacOS/svelpix-desktop"),
                &none,
                &no
            ),
            InstallKind::MacApp {
                bundle: PathBuf::from("/Applications/Svelpix.app")
            }
        );
        assert_eq!(
            detect_with(
                "macos",
                "svelpix",
                Path::new("/usr/local/bin/svelpix"),
                &none,
                &no
            ),
            InstallKind::Unmanaged
        );
    }
}
