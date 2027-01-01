//! The Windows Explorer menu: what it offers and keeping it up to date.
//!
//! The menu is made from the settings with the same profile and format lists
//! as the app and saved for `svelpix-shell`, which only shows it. A worker
//! thread refreshes it whenever settings or language change.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc;

use serde::{Deserialize, Serialize};
use svelpix_core::{ExportFormat, Profile, identity};
use svelpix_i18n::Localizer;
use svelpix_runtime::discover::IMAGE_EXTENSION_GROUPS;
use svelpix_runtime::request::ProfileChoice;
use svelpix_runtime::{Settings, SettingsStore};
use svelpix_shell::{Entry, Icon, MENU_VERSION, Menu, registration};

use crate::app::{format_choices, profile_label};
use crate::instance;

/// What a menu entry does. Saved in the menu and returned on a click.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    OpenQueue,
    OpenConvert,
    Inspect,
    Compress {
        profile: ProfileChoice,
    },
    Convert {
        format: ExportFormat,
        profile: ProfileChoice,
    },
}

fn entry(title: String, icon: Option<Icon>, command: &Command) -> Entry {
    Entry {
        title,
        icon,
        separator: false,
        command: serde_json::to_value(command).unwrap_or_default(),
        children: Vec::new(),
    }
}

fn submenu(title: String, icon: Option<Icon>, children: Vec<Entry>) -> Entry {
    Entry {
        title,
        icon,
        separator: false,
        command: serde_json::Value::Null,
        children,
    }
}

/// The icon a built-in profile has in the app's profile list
/// (`profiles::profile_icon`).
fn profile_icon(profile: &ProfileChoice) -> Option<Icon> {
    match profile {
        ProfileChoice::Builtin(Profile::Lossless) => Some(Icon::Lossless),
        ProfileChoice::Builtin(Profile::MaximumQuality) => Some(Icon::MaximumQuality),
        ProfileChoice::Builtin(Profile::Balanced) => Some(Icon::Balanced),
        ProfileChoice::Builtin(Profile::HighCompression) => Some(Icon::HighCompression),
        ProfileChoice::Builtin(Profile::MaximumCompression) => Some(Icon::MaximumCompression),
        ProfileChoice::Builtin(Profile::WebSharing) => Some(Icon::WebSharing),
        ProfileChoice::Builtin(Profile::Custom(_)) | ProfileChoice::Custom(_) => None,
    }
}

/// Draw a line above the first entry that matches, unless it opens the menu.
fn separate(entries: &mut [Entry], matches: impl Fn(&Entry) -> bool) {
    if let Some(entry) = entries.iter_mut().skip(1).find(|e| matches(e)) {
        entry.separator = true;
    }
}

/// Whether the entry runs a profile the user made.
fn is_custom(entry: &Entry) -> bool {
    matches!(
        serde_json::from_value(entry.command.clone()),
        Ok(Command::Compress {
            profile: ProfileChoice::Custom(_)
        } | Command::Convert {
            profile: ProfileChoice::Custom(_),
            ..
        })
    )
}

/// The menu for these settings: the same profiles, formats and names as in
/// the app.
fn build(settings: &Settings, l10n: &Localizer) -> Entry {
    let profiles = settings.profile_choices();
    let open = |command| entry(l10n.t("explorer-open-app"), Some(Icon::App), &command);
    let mut compress = vec![open(Command::OpenQueue)];
    compress.extend(profiles.iter().map(|(profile, _)| {
        entry(
            profile_label(l10n, profile),
            profile_icon(profile),
            &Command::Compress {
                profile: profile.clone(),
            },
        )
    }));
    separate(&mut compress, |_| true);
    separate(&mut compress, is_custom);
    let mut convert = vec![open(Command::OpenConvert)];
    convert.extend(
        format_choices(l10n)
            .into_iter()
            .filter(|(format, _)| format.supported())
            .map(|(format, name)| {
                let mut profiles: Vec<_> = profiles
                    .iter()
                    .filter(|(_, profile)| {
                        if *profile == Profile::Lossless {
                            format.supports_lossless()
                        } else {
                            !format.always_lossless()
                        }
                    })
                    .map(|(profile, _)| {
                        entry(
                            profile_label(l10n, profile),
                            profile_icon(profile),
                            &Command::Convert {
                                format,
                                profile: profile.clone(),
                            },
                        )
                    })
                    .collect();
                separate(&mut profiles, is_custom);
                submenu(name, None, profiles)
            }),
    );
    separate(&mut convert, |_| true);
    // Say so when a click replaces the originals.
    let compress_title = if settings.replace_originals {
        "action-replace"
    } else {
        "nav-queue"
    };
    submenu(
        identity().display_name.clone(),
        Some(Icon::App),
        vec![
            submenu(l10n.t(compress_title), Some(Icon::Compress), compress),
            submenu(l10n.t("nav-convert"), Some(Icon::Convert), convert),
            entry(
                l10n.t("action-inspect"),
                Some(Icon::Inspect),
                &Command::Inspect,
            ),
        ],
    )
}

/// The installer turns the menu on for the installed copy (not for a
/// portable one that shares its settings).
fn installer_default() -> bool {
    use svelpix_update::InstallKind;
    use winsafe::{HKEY, RegistryValue, co};
    static DEFAULT: OnceLock<bool> = OnceLock::new();
    *DEFAULT.get_or_init(|| {
        let slug = &identity().slug;
        let flag = HKEY::CURRENT_USER.RegGetValue(
            Some(&format!(r"Software\{slug}\Installer")),
            Some("explorermenu"),
            co::RRF::RT_REG_DWORD,
        );
        matches!(flag, Ok(RegistryValue::Dword(1)))
            && InstallKind::detect(slug) == InstallKind::WindowsMsi
    })
}

/// Whether the menu should be shown: the user's choice, else the installer's,
/// which is not for a copy with a settings folder of its own.
pub fn wanted(settings: &Settings) -> bool {
    settings
        .explorer_menu
        .unwrap_or_else(|| !instance::separate() && installer_default())
}

/// Whether both are settings files of the same folder.
fn same_folder(a: Option<&Path>, b: Option<&Path>) -> bool {
    let key = |path: Option<&Path>| path.map(|path| SettingsStore::at(path).instance_key());
    a == b || key(a) == key(b)
}

/// Whether a copy with its own settings folder may write the menu: none is
/// shown, the saved one is its own, or the program it starts is gone. The
/// account has one menu, and another copy's stays as it is.
fn may_take(saved: &io::Result<Menu>, registered: bool, store: Option<&Path>) -> bool {
    !registered
        || saved.as_ref().is_ok_and(|menu| {
            same_folder(menu.settings.as_deref(), store) || !menu.program.exists()
        })
}

fn extensions() -> impl Iterator<Item = &'static str> {
    IMAGE_EXTENSION_GROUPS
        .iter()
        .flat_map(|(_, extensions)| extensions.iter().copied())
}

struct State {
    settings: Settings,
    store: Option<PathBuf>,
    locale: &'static str,
}

/// Handle of the worker thread that keeps the menu in line.
pub struct Sync(mpsc::Sender<State>);

impl Sync {
    /// Start the worker; problems arrive on the returned receiver.
    pub fn start() -> (Self, async_channel::Receiver<String>) {
        let (sender, states) = mpsc::channel::<State>();
        let (errors, received) = async_channel::unbounded();
        let failed = errors.clone();
        let spawned = std::thread::Builder::new()
            .name("svelpix-explorer".into())
            .spawn(move || {
                let mut last = None;
                let mut refused = false;
                while let Ok(mut state) = states.recv() {
                    // Only the newest state matters.
                    while let Ok(newer) = states.try_recv() {
                        state = newer;
                    }
                    if let Err(error) = apply(&state, &mut last, &mut refused) {
                        let _ = errors.try_send(error.to_string());
                    }
                }
            });
        if let Err(error) = spawned {
            let _ = failed.try_send(error.to_string());
        }
        (Self(sender), received)
    }

    pub fn update(&self, settings: &Settings, store: Option<&Path>, locale: &'static str) {
        let _ = self.0.send(State {
            settings: settings.clone(),
            store: store.map(Path::to_path_buf),
            locale,
        });
    }
}

/// `last` is the menu this process saved and registered; `refused`, whether
/// it already said that the menu is another copy's.
fn apply(state: &State, last: &mut Option<Menu>, refused: &mut bool) -> io::Result<()> {
    let folder = svelpix_shell::folder()?;
    if !wanted(&state.settings) {
        *last = None;
        *refused = false;
        // Leave a menu that belongs to other settings alone.
        let ours = Menu::load(&folder).is_ok_and(|menu| menu.settings == state.store);
        if ours && registration::is_enabled() {
            registration::disable(extensions())?;
        }
        return Ok(());
    }
    if instance::separate()
        && !may_take(
            &Menu::load(&folder),
            registration::is_enabled(),
            state.store.as_deref(),
        )
    {
        *last = None;
        if std::mem::replace(refused, true) {
            return Ok(());
        }
        let l10n = Localizer::new(state.locale, &identity().display_name);
        return Err(io::Error::other(l10n.t("settings-explorer-menu-taken")));
    }
    *refused = false;
    let program = std::env::current_exe()?;
    let menu = Menu {
        version: MENU_VERSION,
        settings: state.store.clone(),
        root: build(
            &state.settings,
            &Localizer::new(state.locale, &identity().display_name),
        ),
        program,
    };
    if last.as_ref() == Some(&menu) {
        return Ok(());
    }
    if !Menu::load(&folder).is_ok_and(|saved| saved == menu) {
        menu.save(&folder)?;
    }
    if last.is_none() {
        let dll = menu.program.with_file_name(registration::DLL_NAME);
        registration::enable(&dll, extensions())?;
    }
    *last = Some(menu);
    Ok(())
}

/// Delete the Send to shortcut that versions up to 1.0 could create. A
/// shortcut with the same name that starts something else is left alone.
pub fn remove_send_to_shortcut() {
    if instance::separate() {
        return;
    }
    let Some(folder) = std::env::var_os("APPDATA").map(PathBuf::from) else {
        return;
    };
    let shortcut = folder
        .join(r"Microsoft\Windows\SendTo")
        .join(format!("{}.lnk", identity().display_name));
    let target = format!("{}-desktop.exe", identity().slug);
    if std::fs::read(&shortcut).is_ok_and(|bytes| starts_program(&bytes, &target))
        && let Err(error) = std::fs::remove_file(&shortcut)
    {
        log::warn!("could not remove the old Send to shortcut: {error}");
    }
}

/// Whether a shell link names `target`, in ANSI or UTF-16.
fn starts_program(link: &[u8], target: &str) -> bool {
    const HEADER_SIZE: [u8; 4] = 0x4cu32.to_le_bytes();
    let wide: Vec<u8> = target.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let contains = |name: &[u8]| {
        link.windows(name.len())
            .any(|window| window.eq_ignore_ascii_case(name))
    };
    link.starts_with(&HEADER_SIZE) && (contains(target.as_bytes()) || contains(&wide))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaves<'a>(entry: &'a Entry, found: &mut Vec<&'a Entry>) {
        if entry.children.is_empty() {
            found.push(entry);
        }
        for child in &entry.children {
            leaves(child, found);
        }
    }

    #[test]
    fn menu_offers_the_apps_profiles_and_formats() {
        let mut settings = Settings::default();
        settings
            .custom_profiles
            .insert("Holiday & more".into(), Default::default());
        let l10n = Localizer::new("en", "App");
        let root = build(&settings, &l10n);
        let [compress, convert, inspect] = root.children.as_slice() else {
            panic!("two submenus and Inspect");
        };
        assert_eq!(inspect.command, "inspect");
        // Open in the app, then every profile.
        assert_eq!(
            compress.children.len(),
            1 + settings.profile_choices().len()
        );
        assert_eq!(compress.children[7].title, "Holiday & more");
        assert!(compress.children[1..7].iter().all(|e| e.icon.is_some()));
        // Lines below "Open in" and above the custom profiles.
        let lines = |menu: &Entry| -> Vec<usize> {
            let entries = menu.children.iter().enumerate();
            entries
                .filter(|(_, e)| e.separator)
                .map(|(i, _)| i)
                .collect()
        };
        assert_eq!(lines(compress), [1, 7]);
        assert_eq!(lines(convert), [1]);
        for format in &convert.children[1..] {
            let custom = format.children.iter().position(is_custom);
            assert_eq!(lines(format), Vec::from_iter(custom));
        }
        let stock = build(&Settings::default(), &l10n);
        assert_eq!(lines(&stock.children[0]), [1]);
        let formats = format_choices(&l10n);
        let supported = formats.iter().filter(|(f, _)| f.supported()).count();
        assert_eq!(convert.children.len(), 1 + supported);
        assert_eq!(convert.children[1].title, formats[0].1);

        // Every entry returns a command that names something real.
        let mut found = Vec::new();
        leaves(&root, &mut found);
        for entry in found {
            let command: Command =
                serde_json::from_value(entry.command.clone()).expect("known command");
            match command {
                Command::OpenQueue | Command::OpenConvert | Command::Inspect => {}
                Command::Compress { profile } => {
                    assert!(settings.resolve_profile(&profile).is_some());
                }
                Command::Convert { format, profile } => {
                    let profile = settings.resolve_profile(&profile).expect("profile");
                    settings
                        .convert_request(Vec::new(), format, profile)
                        .expect("usable conversion");
                }
            }
        }

        settings.replace_originals = true;
        assert_ne!(
            build(&settings, &l10n).children[0].title,
            root.children[0].title
        );
    }

    #[test]
    fn shell_uses_the_apps_folder_and_the_installer_knows_every_key() {
        assert_eq!(
            svelpix_shell::STORAGE_KEY,
            svelpix_runtime::settings::STORAGE_KEY
        );
        let package = include_str!("../../../installer/windows/Package.wxs");
        let script = include_str!("../../../scripts/uninstall.ps1");
        assert!(package.contains(&registration::class_key()));
        assert!(script.contains(registration::CLSID));
        for key in registration::handler_keys(["$(var.Extension)"]) {
            assert!(package.contains(&format!("\"{key}\"")), "{key}");
        }
        let extensions: Vec<_> = extensions().collect();
        assert!(package.contains(&format!("in {}?>", extensions.join(";"))));
        assert!(script.contains(&format!("'{}'", extensions.join("', '"))));
    }

    #[test]
    fn a_separate_copy_takes_only_a_menu_that_is_free_or_its_own() {
        let dir = tempfile::tempdir().expect("tmp");
        let program = dir.path().join("app.exe");
        std::fs::write(&program, b"x").expect("program");
        let settings = |folder: &str| dir.path().join(folder).join("settings.toml");
        for folder in ["usual", "own"] {
            std::fs::create_dir(dir.path().join(folder)).expect("folder");
        }
        let menu = |program: PathBuf, folder| -> io::Result<Menu> {
            Ok(Menu {
                version: MENU_VERSION,
                program,
                settings: Some(settings(folder)),
                root: submenu(String::new(), None, Vec::new()),
            })
        };
        let own = Some(settings("own"));
        let may = |saved, registered| may_take(&saved, registered, own.as_deref());
        assert!(!may(menu(program.clone(), "usual"), true));
        assert!(may(menu(program.clone(), "usual"), false), "nothing shown");
        assert!(may(menu(program.clone(), "own"), true));
        assert!(may(menu(program.clone(), "usual/../own"), true));
        assert!(may(menu(dir.path().join("gone.exe"), "usual"), true));
        // Shown, but made by a version this one cannot read.
        assert!(!may(Err(io::Error::other("unknown menu version")), true));
    }

    #[test]
    fn only_our_send_to_shortcut_is_recognized() {
        let link = |target: &str| {
            let mut bytes = 0x4cu32.to_le_bytes().to_vec();
            bytes.push(0);
            bytes.extend(target.encode_utf16().flat_map(u16::to_le_bytes));
            bytes
        };
        assert!(starts_program(
            &link(r"C:\x\App-Desktop.exe"),
            "app-desktop.exe"
        ));
        assert!(!starts_program(&link(r"C:\x\other.exe"), "app-desktop.exe"));
        assert!(!starts_program(b"app-desktop.exe", "app-desktop.exe"));
    }
}
