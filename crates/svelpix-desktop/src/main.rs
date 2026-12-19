//! Svelpix desktop application (GPUI).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
#[cfg(target_os = "linux")]
mod gpu_fallback;
mod instance;
mod logging;
mod model;
mod preview;
mod theme;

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
    let initial_paths: Vec<_> = std::env::args_os()
        .skip(1)
        .map(std::path::PathBuf::from)
        .collect();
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
