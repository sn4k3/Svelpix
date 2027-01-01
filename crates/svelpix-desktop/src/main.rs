//! Svelpix desktop application (GPUI).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
#[cfg(windows)]
mod explorer_job;
#[cfg(windows)]
mod explorer_menu;
#[cfg(target_os = "linux")]
mod gpu_fallback;
mod inspector;
mod instance;
mod job;
#[cfg(windows)]
mod local_files;
mod logging;
mod logon_startup;
mod model;
mod preview;
mod rows;
#[cfg(windows)]
mod taskbar;
mod theme;
mod tray;
#[cfg(windows)]
mod window_controls;

use std::ffi::OsString;

use crate::tray::LaunchStart;
use gpui_kit::TaskExt as _;
use gpui_kit::component::TitleBar;
use gpui_kit::{AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use instance::{Launch, SignInLaunch};
use svelpix_core::identity;
use svelpix_runtime::{Settings, SettingsStore};

fn main() -> std::io::Result<()> {
    logging::init();
    // The uninstaller's requests: no window, and no running instance involved.
    #[cfg(windows)]
    if std::env::args_os().skip(1).eq([logon_startup::REMOVE_ARG]) {
        return logon_startup::remove_own();
    }
    #[cfg(windows)]
    if std::env::args_os().skip(1).eq([local_files::REMOVE_ARG]) {
        return local_files::remove();
    }
    // Before anything else (single instance lock, windows): may replace
    // the process.
    #[cfg(target_os = "linux")]
    gpu_fallback::reexec_if_software_only();
    let args = std::env::args_os().skip(1);
    #[cfg(windows)]
    let (launch, legacy_sign_in_arg, menu_store) = {
        let args: Vec<_> = args.collect();
        match args.as_slice() {
            _ if let Some(launch) = sign_in_launch(&args) => (launch, false, None),
            [flag] if flag == logon_startup::LEGACY_ARG => (
                Launch {
                    sign_in: Some(SignInLaunch::Minimized),
                    ..Launch::default()
                },
                true,
                None,
            ),
            [flag, request] if flag == svelpix_shell::REQUEST_ARG => {
                match explorer_job::handle(request.as_ref())? {
                    // The click was for the app itself.
                    Some((launch, store)) => (launch, false, store),
                    None => return Ok(()),
                }
            }
            _ => (launch_from(args), false, None),
        }
    };
    #[cfg(not(windows))]
    let launch = {
        let args: Vec<_> = args.collect();
        sign_in_launch(&args).unwrap_or_else(|| launch_from(args))
    };
    // A click in the Explorer menu goes to the app of the settings it was made
    // from; any other start, to the one the environment names.
    #[cfg(windows)]
    let store = menu_store.or_else(SettingsStore::default_location);
    #[cfg(not(windows))]
    let store = SettingsStore::default_location();
    let (sender, requests) = async_channel::unbounded();
    let Some(_instance) = instance::acquire(&launch, store.as_ref(), sender.clone())? else {
        return Ok(());
    };
    let (settings, warning, legacy_tray) = store.as_ref().map_or(
        (Settings::default(), None, false),
        SettingsStore::load_with_legacy_tray,
    );
    if let Some(w) = &warning {
        eprintln!("warning: {w}");
    }
    let recovered = warning.is_some();
    #[cfg(windows)]
    let launch = {
        let mut launch = launch;
        let migrated = match logon_startup::rewrite_own_legacy(legacy_tray, settings.tray_icon) {
            Ok(migrated) => migrated,
            Err(error) => {
                log::warn!("could not migrate legacy Windows startup entry: {error}");
                None
            }
        };
        if legacy_sign_in_arg {
            let next = migrated.unwrap_or_else(|| {
                logon_startup::migrated_legacy_mode(legacy_tray, settings.tray_icon)
            });
            launch.sign_in = Some(match next {
                logon_startup::LogonStart::Tray => SignInLaunch::Tray,
                logon_startup::LogonStart::Minimized | logon_startup::LogonStart::Off => {
                    SignInLaunch::Minimized
                }
            });
        }
        if migrated.is_some()
            && legacy_tray
            && let Some(store) = &store
            && let Err(error) = store.save(&settings)
        {
            log::warn!("could not save migrated settings: {error}");
        }
        launch
    };
    #[cfg(not(windows))]
    let _ = legacy_tray;
    if let Some(store) = &store
        && settings.backup_retention_days > 0
    {
        use svelpix_runtime::replace::{Journal, apply_backup_retention};
        let retention = Journal::open(&store.journal_path()).and_then(|journal| {
            apply_backup_retention(
                &journal,
                settings.backup_retention_days,
                svelpix_runtime::history::unix_now(),
            )
        });
        if let Err(error) = retention {
            log::warn!("automatic backup retention at startup failed: {error}");
        }
    }
    let application = gpui_kit::application()
        .with_assets(assets::AppAssets)
        .with_quit_mode(gpui_kit::QuitMode::LastWindowClosed);
    #[cfg(target_os = "macos")]
    {
        let opened = sender.clone();
        application.on_open_urls(move |urls| {
            let paths = urls
                .iter()
                .filter_map(|s| url::Url::parse(s).ok()?.to_file_path().ok())
                .map(Into::into)
                .collect();
            let _ = opened.try_send(instance::Request::Launch(Launch {
                paths,
                ..Launch::default()
            }));
        });
        let reopened = sender.clone();
        application.on_reopen(move |_| {
            let _ = reopened.try_send(instance::Request::Launch(Launch::default()));
        });
    }
    application.run(move |cx| {
        gpui_kit::init(cx);
        cx.bind_keys(app::key_bindings());
        let mut tray = tray::Tray::new(sender);
        if settings.tray_icon {
            tray.show(app::tray_menu(&settings));
        }
        let start = tray::start_mode(&settings, &launch, tray.available());
        let saved = settings
            .saved_window_size
            .filter(|_| settings.restore_window_size);
        let options = WindowOptions {
            focus: matches!(start, LaunchStart::Window | LaunchStart::Maximized),
            // Linux has no hidden windows; the app closes it again.
            show: start != LaunchStart::Tray || cfg!(target_os = "linux"),
            ..window_options(saved, start == LaunchStart::Maximized, cx)
        };
        let external = app::External {
            launch,
            requests,
            tray,
        };
        #[cfg(target_os = "linux")]
        let initial = options.window_bounds.map(|bounds| bounds.get_bounds().size);
        gpui_kit::open_window(options, cx, move |window, cx| {
            if start == LaunchStart::Minimized {
                // Queue minimization before Windows shows the first frame.
                window.minimize_window();
            }
            cx.new(|cx| {
                let app = app::SvelpixApp::new(
                    settings,
                    store,
                    recovered,
                    external,
                    start == LaunchStart::Tray,
                    window,
                    cx,
                );
                #[cfg(target_os = "linux")]
                let app = match initial {
                    Some(size) => app.with_initial_window_size(size),
                    None => app,
                };
                app
            })
        })
        .detach_and_log_err(cx);
    });
    Ok(())
}

/// The main window, centered, with a `saved` width, height and maximized
/// state or the usual size.
fn window_options(
    saved: Option<(u32, u32, bool)>,
    maximized: bool,
    cx: &gpui_kit::App,
) -> WindowOptions {
    let visible = cx.primary_display().map(|display| display.visible_bounds());
    let minimum = size(px(880.), px(600.));
    let (width, height, was_maximized) = saved.unwrap_or((1100, 840, false));
    let requested = size(
        px(width as f32).max(minimum.width),
        px(height as f32).max(minimum.height),
    );
    let bounds = visible.map_or_else(
        || Bounds::centered(None, requested, cx),
        |area| {
            let opening = size(
                requested.width.min(area.size.width),
                requested.height.min(area.size.height),
            );
            Bounds {
                origin: area.origin
                    + gpui_kit::point(
                        (area.size.width - opening.width) / 2.,
                        (area.size.height - opening.height) / 2.,
                    ),
                size: opening,
            }
        },
    );
    WindowOptions {
        app_id: Some(svelpix_core::identity::app_id().to_owned()),
        #[cfg(target_os = "linux")]
        icon: Some(std::sync::Arc::new(
            image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/logo.png")))
                .expect("generated icon")
                .into_rgba8(),
        )),
        window_bounds: Some(if maximized || was_maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }),
        window_min_size: Some(minimum),
        titlebar: Some(TitlebarOptions {
            title: Some(identity().window_title().into()),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

/// The launch a startup entry asks for.
fn sign_in_launch(args: &[OsString]) -> Option<Launch> {
    let sign_in = match args {
        [flag] if flag == logon_startup::MINIMIZED_ARG => SignInLaunch::Minimized,
        [flag] if flag == logon_startup::TRAY_ARG => SignInLaunch::Tray,
        _ => return None,
    };
    Some(Launch {
        sign_in: Some(sign_in),
        ..Launch::default()
    })
}

fn launch_from(args: impl IntoIterator<Item = OsString>) -> Launch {
    // Keep an invalid argument from blocking the whole single-instance handoff.
    // Discovery handles missing or unreadable paths just like other imports.
    Launch {
        paths: args
            .into_iter()
            .filter_map(|arg| std::path::absolute(arg).ok())
            .map(Into::into)
            .collect(),
        ..Launch::default()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStringExt as _;
    use std::path::{Path, PathBuf};

    #[test]
    fn launch_keeps_a_large_selection_with_long_and_non_unicode_paths() {
        let selection = PathBuf::from("a folder")
            .join("a".repeat(120))
            .join("b".repeat(120))
            .join("c".repeat(120));
        let non_unicode = OsString::from_wide(&[0xd800, b'.'.into(), b'x'.into()]);
        let mut selected = vec![selection.join(non_unicode), selection.clone()];
        selected.extend((0..128).map(|i| selection.join(format!("photo {i}.jpg"))));
        let mut args: Vec<_> = selected
            .iter()
            .map(|path| path.as_os_str().to_owned())
            .collect();
        args.insert(1, OsString::new());
        let paths = launch_from(args).paths;
        assert_eq!(paths.len(), selected.len());
        for (path, selected) in paths.iter().zip(selected) {
            let path = Path::new(path);
            assert!(path.is_absolute());
            assert!(path.ends_with(selected));
        }
    }
}
