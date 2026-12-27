//! The tray icon: notification area on Windows, menu bar on macOS and the
//! StatusNotifierItem protocol on Linux.
//!
//! This module draws the icon and its menu, and reports what was chosen. The
//! decisions that depend on a working tray are plain functions here; hiding
//! and showing the window is in `app::tray`.

use async_channel::Sender;
use svelpix_runtime::settings::{Settings, StartMode};

use crate::instance::{Launch, Request};

/// An entry of the tray menu, or a click on the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
    ToggleWatching,
    CheckForUpdates,
    Settings,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Command(Command),
    /// The desktop's tray appeared or went away (Linux).
    #[cfg(target_os = "linux")]
    HostChanged,
    /// It may have been gone for a while.
    #[cfg(target_os = "linux")]
    HostLost,
}

/// Localized texts and state of the icon and its menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    pub tooltip: String,
    pub open: String,
    pub watch: String,
    /// Whether watched folders are running; `None` without any.
    pub watching: Option<bool>,
    pub updates: String,
    pub settings: String,
    pub quit: String,
}

/// How to open the window for this launch. Files are always shown, sign-in
/// never opens a normal window, and without a tray icon the window is
/// minimized instead of hidden.
pub fn start_mode(settings: &Settings, launch: &Launch, tray: bool) -> StartMode {
    if !launch.paths.is_empty() {
        return StartMode::Window;
    }
    match settings.start_mode {
        StartMode::Tray if !tray => StartMode::Minimized,
        StartMode::Window if launch.start_minimized => StartMode::Minimized,
        mode => mode,
    }
}

/// Whether closing the window hides it: only while there is an icon to bring
/// it back.
pub fn closes_to_tray(settings: &Settings, tray: bool) -> bool {
    settings.tray_icon && settings.close_to_tray && tray
}

/// The icon, while it is shown. Dropping it removes the icon.
pub struct Tray {
    requests: Sender<Request>,
    icon: Option<platform::Icon>,
    available: bool,
}

impl Tray {
    pub fn new(requests: Sender<Request>) -> Self {
        Self {
            requests,
            icon: None,
            available: false,
        }
    }

    /// Add the icon, or update the texts and state of the one there is.
    pub fn show(&mut self, menu: Menu) {
        match &mut self.icon {
            Some(icon) => icon.update(menu),
            None => match platform::Icon::new(menu, self.requests.clone()) {
                Ok(icon) => self.icon = Some(icon),
                Err(error) => log::warn!("tray icon: {error}"),
            },
        }
        self.check();
    }

    pub fn hide(&mut self) {
        self.icon = None;
        self.available = false;
    }

    /// Whether the icon is really there: asks the system.
    pub fn check(&mut self) -> bool {
        self.available = self.icon.as_ref().is_some_and(platform::Icon::is_shown);
        self.available
    }

    /// Asks the app, when called, to look whether the tray is still gone.
    #[cfg(target_os = "linux")]
    pub fn host_lost_reporter(&self) -> impl FnOnce() + use<> {
        let requests = self.requests.clone();
        move || {
            let _ = requests.try_send(Request::Tray(Event::HostLost));
        }
    }

    /// The result of the last [`Self::check`].
    pub fn available(&self) -> bool {
        self.available
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod platform {
    use std::sync::Arc;

    use tray_icon::menu::{CheckMenuItem, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{TrayIcon, TrayIconBuilder};

    use super::{Command, Event, Menu, Request, Sender};

    type Error = Box<dyn std::error::Error>;

    const COMMANDS: [(Command, &str); 5] = [
        (Command::Open, "open"),
        (Command::ToggleWatching, "watch"),
        (Command::CheckForUpdates, "updates"),
        (Command::Settings, "settings"),
        (Command::Quit, "quit"),
    ];

    pub struct Icon {
        icon: TrayIcon,
        tooltip: String,
        open: MenuItem,
        watch: CheckMenuItem,
        updates: MenuItem,
        settings: MenuItem,
        quit: MenuItem,
    }

    fn id(command: Command) -> &'static str {
        COMMANDS
            .iter()
            .find(|(known, _)| *known == command)
            .map_or("", |(_, id)| id)
    }

    /// The executable's own icon, which has a frame for every display scale.
    #[cfg(windows)]
    fn with_image(builder: TrayIconBuilder) -> Result<TrayIconBuilder, Error> {
        Ok(builder.with_icon(tray_icon::Icon::from_resource(1, None)?))
    }

    /// A template image: macOS uses its shape only and picks the color that
    /// is legible on the menu bar.
    #[cfg(target_os = "macos")]
    fn with_image(builder: TrayIconBuilder) -> Result<TrayIconBuilder, Error> {
        let image =
            image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/tray-36.png")))?
                .into_rgba8();
        let (width, height) = image.dimensions();
        let icon = tray_icon::Icon::from_rgba_with_scale(image.into_raw(), width, height, 2.0)?;
        Ok(builder.with_icon_templated(icon))
    }

    impl Icon {
        pub fn new(menu: Menu, requests: Sender<Request>) -> Result<Self, Error> {
            let item =
                |command, text: &str| MenuItem::with_id(id(command), escape(text), true, None);
            let open = item(Command::Open, &menu.open);
            let watch = CheckMenuItem::with_id(
                id(Command::ToggleWatching),
                escape(&menu.watch),
                menu.watching.is_some(),
                menu.watching == Some(true),
                None,
            );
            let updates = item(Command::CheckForUpdates, &menu.updates);
            let settings = item(Command::Settings, &menu.settings);
            let quit = item(Command::Quit, &menu.quit);
            let entries = tray_icon::menu::Menu::with_items(&[
                &open,
                &PredefinedMenuItem::separator(),
                &watch,
                &updates,
                &settings,
                &PredefinedMenuItem::separator(),
                &quit,
            ])?;

            let chosen = requests.clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                if let Some((command, _)) = COMMANDS.iter().find(|(_, id)| event.id == *id) {
                    let _ = chosen.try_send(Request::Tray(Event::Command(*command)));
                }
            })));
            // macOS opens the menu on a click; elsewhere a click opens the app.
            #[cfg(windows)]
            tray_icon::TrayIconEvent::set_event_handler(Some(move |event| {
                use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    let _ = requests.try_send(Request::Tray(Event::Command(Command::Open)));
                }
            }));
            let icon = with_image(TrayIconBuilder::new())?
                .with_tooltip(&menu.tooltip)
                .with_menu(Box::new(entries))
                .with_menu_on_left_click(cfg!(target_os = "macos"))
                .build()?;
            Ok(Self {
                icon,
                tooltip: menu.tooltip,
                open,
                watch,
                updates,
                settings,
                quit,
            })
        }

        /// Changes the entries in place, so an open menu stays open.
        pub fn update(&mut self, menu: Menu) {
            self.open.set_text(escape(&menu.open));
            self.watch.set_text(escape(&menu.watch));
            self.watch.set_enabled(menu.watching.is_some());
            self.watch.set_checked(menu.watching == Some(true));
            self.updates.set_text(escape(&menu.updates));
            self.settings.set_text(escape(&menu.settings));
            self.quit.set_text(escape(&menu.quit));
            self.tooltip = menu.tooltip;
        }

        /// Windows accepts a change only for an icon that is in the
        /// notification area; adding one fails silently while Explorer is
        /// not ready.
        pub fn is_shown(&self) -> bool {
            self.icon.set_tooltip(Some(&self.tooltip)).is_ok()
        }
    }

    /// `&` marks the access key of a menu entry.
    fn escape(text: &str) -> String {
        text.replace('&', "&&")
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use ksni::blocking::{Handle, TrayMethods as _};
    use ksni::menu::{CheckmarkItem, StandardItem};
    use ksni::{Error, MenuItem, OfflineReason, ToolTip};

    use super::{Command, Event, Menu, Request, Sender};

    #[derive(Clone)]
    struct Item {
        menu: Menu,
        pixmaps: Vec<ksni::Icon>,
        requests: Sender<Request>,
        online: Arc<AtomicBool>,
    }

    impl Item {
        fn send(&self, command: Command) {
            let _ = self
                .requests
                .try_send(Request::Tray(Event::Command(command)));
        }

        fn set_online(&self, online: bool) {
            self.online.store(online, Ordering::Relaxed);
            let _ = self.requests.try_send(Request::Tray(Event::HostChanged));
        }
    }

    impl ksni::Tray for Item {
        fn id(&self) -> String {
            svelpix_core::identity::app_id().to_owned()
        }

        fn title(&self) -> String {
            self.menu.tooltip.clone()
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            self.pixmaps.clone()
        }

        fn tool_tip(&self) -> ToolTip {
            ToolTip {
                title: self.menu.tooltip.clone(),
                ..ToolTip::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            self.send(Command::Open);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let entry = |command, text: &str| {
                MenuItem::from(StandardItem {
                    label: escape(text),
                    activate: Box::new(move |item: &mut Self| item.send(command)),
                    ..StandardItem::default()
                })
            };
            vec![
                entry(Command::Open, &self.menu.open),
                MenuItem::Separator,
                CheckmarkItem {
                    label: escape(&self.menu.watch),
                    enabled: self.menu.watching.is_some(),
                    checked: self.menu.watching == Some(true),
                    activate: Box::new(|item: &mut Self| item.send(Command::ToggleWatching)),
                    ..CheckmarkItem::default()
                }
                .into(),
                entry(Command::CheckForUpdates, &self.menu.updates),
                entry(Command::Settings, &self.menu.settings),
                MenuItem::Separator,
                entry(Command::Quit, &self.menu.quit),
            ]
        }

        fn watcher_online(&self) {
            self.set_online(true);
        }

        fn watcher_offline(&self, _: OfflineReason) -> bool {
            self.set_online(false);
            // Keep running, so the icon comes back with the tray.
            true
        }
    }

    pub struct Icon {
        handle: Handle<Item>,
        online: Arc<AtomicBool>,
    }

    impl Icon {
        pub fn new(menu: Menu, requests: Sender<Request>) -> Result<Self, Error> {
            let online = Arc::new(AtomicBool::new(true));
            let item = Item {
                menu,
                pixmaps: pixmaps(),
                requests,
                online: Arc::clone(&online),
            };
            let handle = match item.clone().spawn() {
                // No tray on this desktop, or not yet: wait for one.
                Err(error @ (Error::Watcher(_) | Error::WontShow)) => {
                    log::info!("no tray on this desktop yet: {error}");
                    online.store(false, Ordering::Relaxed);
                    item.assume_sni_available(true).spawn()?
                }
                spawned => spawned?,
            };
            Ok(Self { handle, online })
        }

        pub fn update(&mut self, menu: Menu) {
            self.handle.update(|item| item.menu = menu);
        }

        pub fn is_shown(&self) -> bool {
            self.online.load(Ordering::Relaxed) && !self.handle.is_closed()
        }
    }

    impl Drop for Icon {
        fn drop(&mut self) {
            self.handle.shutdown().wait();
        }
    }

    /// The app symbol in the sizes panels use, as ARGB. Its colors are
    /// legible on light and dark panels.
    fn pixmaps() -> Vec<ksni::Icon> {
        [
            include_bytes!(concat!(env!("OUT_DIR"), "/tray-22.png")).as_slice(),
            include_bytes!(concat!(env!("OUT_DIR"), "/tray-32.png")).as_slice(),
            include_bytes!(concat!(env!("OUT_DIR"), "/tray-64.png")).as_slice(),
        ]
        .into_iter()
        .filter_map(|png| {
            let image = image::load_from_memory(png).ok()?.into_rgba8();
            let (width, height) = image.dimensions();
            let mut data = image.into_raw();
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel.rotate_right(1);
            }
            Some(ksni::Icon {
                width: width.cast_signed(),
                height: height.cast_signed(),
                data,
            })
        })
        .collect()
    }

    /// `_` marks the access key of a menu entry.
    fn escape(text: &str) -> String {
        text.replace('_', "__")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(files: usize, sign_in: bool) -> Launch {
        Launch {
            paths: vec!["photo.jpg".into(); files],
            start_minimized: sign_in,
            ..Launch::default()
        }
    }

    #[test]
    fn a_window_is_never_hidden_without_a_tray_icon() {
        for start in [StartMode::Window, StartMode::Minimized, StartMode::Tray] {
            let settings = Settings {
                start_mode: start,
                close_to_tray: true,
                ..Settings::default()
            };
            for launch in [launch(0, false), launch(0, true), launch(1, false)] {
                assert_ne!(start_mode(&settings, &launch, false), StartMode::Tray);
            }
            assert!(!closes_to_tray(&settings, false));
        }
    }

    #[test]
    fn launch_follows_the_start_mode_except_for_files_and_sign_in() {
        let with = |start_mode| Settings {
            start_mode,
            ..Settings::default()
        };
        let hidden = with(StartMode::Tray);
        assert_eq!(
            start_mode(&hidden, &launch(0, false), true),
            StartMode::Tray
        );
        assert_eq!(start_mode(&hidden, &launch(0, true), true), StartMode::Tray);
        // Files opened by the user must be seen.
        assert_eq!(
            start_mode(&hidden, &launch(2, false), true),
            StartMode::Window
        );
        // Signing in stays unobtrusive with the default mode.
        let normal = with(StartMode::Window);
        assert_eq!(
            start_mode(&normal, &launch(0, true), true),
            StartMode::Minimized
        );
        assert_eq!(
            start_mode(&normal, &launch(0, false), true),
            StartMode::Window
        );
    }

    #[test]
    fn closing_quits_unless_both_switches_are_on() {
        let with = |tray_icon, close_to_tray| Settings {
            tray_icon,
            close_to_tray,
            ..Settings::default()
        };
        assert!(!closes_to_tray(&Settings::default(), true));
        assert!(!closes_to_tray(&with(false, true), true));
        assert!(closes_to_tray(&with(true, true), true));
    }
}
