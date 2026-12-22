//! Svelpix desktop application (GPUI).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
#[cfg(windows)]
mod explorer_integration;
#[cfg(target_os = "linux")]
mod gpu_fallback;
mod instance;
mod logging;
mod model;
mod preview;
#[cfg(any(windows, test))]
mod shell_link;
mod theme;

use std::ffi::OsString;
use std::path::PathBuf;

use gpui_kit::TaskExt as _;
use gpui_kit::component::TitleBar;
use gpui_kit::{AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use svelpix_core::identity;
use svelpix_runtime::{Settings, SettingsStore};

fn main() -> std::io::Result<()> {
    logging::init();
    // Before anything else (single instance lock, windows): may replace
    // the process.
    #[cfg(target_os = "linux")]
    gpu_fallback::reexec_if_software_only();
    let initial_paths = launch_paths(std::env::args_os().skip(1));
    let (sender, requests) = async_channel::unbounded();
    let Some(_instance) = instance::acquire(&initial_paths, sender.clone())? else {
        return Ok(());
    };
    let store = SettingsStore::default_location();
    let (settings, warning) = store
        .as_ref()
        .map_or((Settings::default(), None), SettingsStore::load);
    if let Some(w) = &warning {
        eprintln!("warning: {w}");
    }
    let recovered = warning.is_some();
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
            let files = urls
                .iter()
                .filter_map(|s| url::Url::parse(s).ok()?.to_file_path().ok())
                .collect();
            let _ = opened.try_send(files);
        });
        application.on_reopen(move |_| {
            let _ = sender.try_send(Vec::new());
        });
    }
    application.run(move |cx| {
        gpui_kit::init(cx);
        cx.bind_keys(app::key_bindings());
        let options = WindowOptions {
            app_id: Some(svelpix_core::identity::app_id().to_owned()),
            #[cfg(target_os = "linux")]
            icon: Some(std::sync::Arc::new(
                image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/logo.png")))
                    .expect("generated icon")
                    .into_rgba8(),
            )),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1100.), px(760.)),
                cx,
            ))),
            window_min_size: Some(size(px(880.), px(600.))),
            titlebar: Some(TitlebarOptions {
                title: Some(identity().window_title().into()),
                ..TitleBar::title_bar_options()
            }),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| {
                app::SvelpixApp::new(
                    settings,
                    store,
                    recovered,
                    initial_paths,
                    requests,
                    window,
                    cx,
                )
            })
        })
        .detach_and_log_err(cx);
    });
    Ok(())
}

fn launch_paths(args: impl IntoIterator<Item = OsString>) -> Vec<PathBuf> {
    // Keep an invalid argument from blocking the whole single-instance handoff.
    // Discovery handles missing or unreadable paths just like other imports.
    args.into_iter()
        .filter_map(|arg| std::path::absolute(arg).ok())
        .collect()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStringExt as _;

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
        let paths = launch_paths(args);
        assert_eq!(paths.len(), selected.len());
        for (path, selected) in paths.iter().zip(selected) {
            assert!(path.is_absolute());
            assert!(path.ends_with(selected));
        }
    }
}
