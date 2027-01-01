//! The taskbar button of one of the app's windows: its progress and the
//! buttons of its preview. Every call is on the window's own thread, and a
//! failing call is ignored: the taskbar only mirrors what the window shows.
#![allow(unsafe_code)]

use std::cell::Cell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, TBPF_ERROR,
    TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, THB_FLAGS, THB_ICON,
    THB_TOOLTIP, THBF_DISABLED, THBF_ENABLED, THBF_HIDDEN, THBN_CLICKED, THUMBBUTTON, TaskbarList,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, GetWindowThreadProcessId, HICON, LR_DEFAULTCOLOR,
    RegisterWindowMessageW, SM_CXSMICON, WM_COMMAND, WM_NCDESTROY,
};
use windows::core::w;

/// What the button shows behind its icon.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Progress {
    #[default]
    None,
    /// Working, with no known share done.
    Busy,
    Normal {
        done: u64,
        total: u64,
    },
    Paused {
        done: u64,
        total: u64,
    },
    /// Full and red.
    Error,
}

/// One button under the window's preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    /// `size * size` pixels, straight (not premultiplied) RGBA.
    pub icon: Vec<u8>,
    pub size: u32,
    pub tooltip: String,
    pub enabled: bool,
    pub hidden: bool,
}

/// The preview's toolbar is fixed once added, so it always has this many.
pub const BUTTONS: usize = 2;

/// Arbitrary, but ours: identifies the subclass on the window.
const SUBCLASS_ID: usize = 0x5356_5054;
/// Command ids of the buttons; menus and accelerators use low ones.
const FIRST_ID: u16 = 0xB000;

/// What the window procedure shares with its owner.
struct Shared {
    /// Called with the index of a clicked button. It runs inside the window
    /// procedure, so it may only hand the click on.
    clicked: Box<dyn Fn(usize)>,
    /// Registered by Windows for "your taskbar button exists (again)".
    created_message: u32,
    created: Cell<bool>,
    installed: Cell<bool>,
}

pub struct Taskbar {
    hwnd: HWND,
    shared: Rc<Shared>,
    list: Option<ITaskbarList3>,
    progress: Progress,
    buttons: Option<[Button; BUTTONS]>,
    icons: [HICON; BUTTONS],
    added: bool,
}

impl std::fmt::Debug for Taskbar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Taskbar")
            .field("progress", &self.progress)
            .field("added", &self.added)
            .finish_non_exhaustive()
    }
}

/// Whether the taskbar is light, so that dark icons are needed.
#[must_use]
pub fn light_taskbar() -> bool {
    windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_u32("SystemUsesLightTheme"))
        .is_ok_and(|light| light != 0)
}

impl Taskbar {
    /// Watch the window `hwnd` of the calling thread. `clicked` gets the index
    /// of a clicked preview button and must not touch the window itself.
    #[must_use]
    pub fn attach(hwnd: isize, clicked: impl Fn(usize) + 'static) -> Option<Self> {
        let hwnd = HWND(hwnd as *mut _);
        // SAFETY: both calls only read; a stale handle gives thread 0.
        let own = unsafe { GetWindowThreadProcessId(hwnd, None) == GetCurrentThreadId() };
        if !own {
            return None;
        }
        // SAFETY: the name is a valid, terminated wide string.
        let created_message = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };
        let shared = Rc::new(Shared {
            clicked: Box::new(clicked),
            created_message,
            created: Cell::new(false),
            installed: Cell::new(true),
        });
        let data = Rc::into_raw(shared.clone());
        // SAFETY: the window belongs to this thread, and `data` stays valid
        // until the subclass is removed, which releases it (see `remove`).
        let set = unsafe {
            SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, data as usize).as_bool()
        };
        if !set {
            // SAFETY: the window did not take `data`, so it is released here.
            drop(unsafe { Rc::from_raw(data) });
            return None;
        }
        Some(Self {
            hwnd,
            shared,
            list: None,
            progress: Progress::None,
            buttons: None,
            icons: [HICON::default(); BUTTONS],
            added: false,
        })
    }

    /// The size in pixels for button icons at the window's scale.
    #[must_use]
    pub fn icon_size(&self) -> u32 {
        // SAFETY: both calls only read; a stale handle gives DPI 0, and then
        // the metric for 96 DPI is used.
        let size = unsafe {
            let dpi = GetDpiForWindow(self.hwnd);
            GetSystemMetricsForDpi(SM_CXSMICON, if dpi == 0 { 96 } else { dpi })
        };
        u32::try_from(size).unwrap_or(16).clamp(16, 64)
    }

    /// Show `progress` and, once any were asked for, `buttons`. Only changes
    /// reach Windows, and everything again after it made a new button.
    pub fn show(&mut self, progress: Progress, buttons: Option<[Button; BUTTONS]>) {
        // A new button (the window was shown again, or Explorer restarted)
        // has neither progress nor toolbar.
        let created = self.shared.created.take();
        if created {
            self.list = None;
            self.added = false;
        }
        if created || progress != self.progress {
            self.progress = progress;
            if self.set_progress().is_none() {
                self.list = None;
            }
        }
        if let Some(buttons) = buttons {
            let changed = self.buttons.as_ref() != Some(&buttons);
            if changed || !self.added {
                self.set_buttons(buttons);
            }
        }
    }

    fn list(&mut self) -> Option<ITaskbarList3> {
        if self.list.is_none() {
            // SAFETY: COM is initialized on a GUI thread, and `HrInit` is
            // called before any other method.
            self.list = unsafe {
                CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                    .and_then(|list| list.HrInit().map(|()| list))
                    .ok()
            };
        }
        self.list.clone()
    }

    fn set_progress(&mut self) -> Option<()> {
        let list = self.list()?;
        let (state, value) = match self.progress {
            Progress::None => (TBPF_NOPROGRESS, None),
            Progress::Busy => (TBPF_INDETERMINATE, None),
            Progress::Normal { done, total } => (TBPF_NORMAL, Some((done, total))),
            Progress::Paused { done, total } => (TBPF_PAUSED, Some((done, total))),
            Progress::Error => (TBPF_ERROR, Some((1, 1))),
        };
        // SAFETY: `list` is initialized; Windows checks the window handle.
        unsafe {
            list.SetProgressState(self.hwnd, state).ok()?;
            if let Some((done, total)) = value {
                list.SetProgressValue(self.hwnd, done, total).ok()?;
            }
        }
        Some(())
    }

    fn set_buttons(&mut self, buttons: [Button; BUTTONS]) {
        let Some(list) = self.list() else {
            return;
        };
        let icons = std::array::from_fn(|i| icon(&buttons[i]).unwrap_or_default());
        let mut native = [THUMBBUTTON::default(); BUTTONS];
        for (index, (native, button)) in native.iter_mut().zip(&buttons).enumerate() {
            native.dwMask = THB_ICON | THB_TOOLTIP | THB_FLAGS;
            native.iId = u32::from(FIRST_ID) + index as u32;
            native.hIcon = icons[index];
            // The last unit stays zero.
            let room = native.szTip.len() - 1;
            for (slot, unit) in native.szTip[..room]
                .iter_mut()
                .zip(button.tooltip.encode_utf16())
            {
                *slot = unit;
            }
            native.dwFlags = if button.hidden {
                THBF_HIDDEN
            } else if button.enabled {
                THBF_ENABLED
            } else {
                THBF_DISABLED
            };
        }
        // SAFETY: `list` is initialized and the array and its icons are valid
        // for the call.
        let done = unsafe {
            if self.added {
                list.ThumbBarUpdateButtons(self.hwnd, &native).is_ok()
            } else {
                // Adding fails while the window has no button, and when it
                // already has the toolbar.
                list.ThumbBarAddButtons(self.hwnd, &native).is_ok()
                    || list.ThumbBarUpdateButtons(self.hwnd, &native).is_ok()
            }
        };
        self.added = done;
        self.buttons = Some(buttons);
        release(std::mem::replace(&mut self.icons, icons));
    }
}

impl Drop for Taskbar {
    fn drop(&mut self) {
        remove(self.hwnd, &self.shared);
        release(self.icons);
    }
}

/// An icon from straight RGBA pixels.
fn icon(button: &Button) -> Option<HICON> {
    let size = usize::try_from(button.size).ok()?;
    if size == 0 || button.icon.len() != size.checked_mul(size)?.checked_mul(4)? {
        return None;
    }
    // The icon resource format: a bitmap header with twice the height, the
    // pixels bottom up as BGRA, then a one-bit mask (unused with alpha).
    let mask = size.div_ceil(32) * 4 * size;
    let mut data = Vec::with_capacity(40 + button.icon.len() + mask);
    data.extend_from_slice(&40u32.to_le_bytes());
    data.extend_from_slice(&button.size.to_le_bytes());
    data.extend_from_slice(&(button.size * 2).to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&32u16.to_le_bytes());
    data.resize(40, 0);
    for row in button.icon.chunks_exact(size * 4).rev() {
        for pixel in row.as_chunks::<4>().0 {
            data.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    data.resize(data.len() + mask, 0);
    let side = i32::try_from(button.size).ok()?;
    // SAFETY: `data` holds a complete icon image of that size.
    unsafe { CreateIconFromResourceEx(&data, true, 0x0003_0000, side, side, LR_DEFAULTCOLOR) }.ok()
}

fn release(icons: [HICON; BUTTONS]) {
    for icon in icons {
        if !icon.is_invalid() {
            // SAFETY: created by `icon` and no longer used.
            let _ = unsafe { DestroyIcon(icon) };
        }
    }
}

/// Take the subclass off the window and release its share, once.
fn remove(hwnd: HWND, shared: &Rc<Shared>) {
    if shared.installed.replace(false) {
        // SAFETY: this is the thread that set the subclass (`Taskbar` is not
        // `Send`), and the pointer is the one `Rc::into_raw` gave for it. The
        // owner or the caller still holds another share.
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
            drop(Rc::from_raw(Rc::as_ptr(shared)));
        }
    }
}

/// Sees every message first and passes all of them on but its own clicks.
unsafe extern "system" fn subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: `data` comes from `Rc::into_raw` and is released only after the
    // subclass is gone. Taking a share keeps it alive for this call.
    let shared = unsafe {
        let data = data as *const Shared;
        Rc::increment_strong_count(data);
        Rc::from_raw(data)
    };
    if message == WM_COMMAND && (wparam.0 >> 16) as u32 == THBN_CLICKED {
        let index = (wparam.0 as u16).wrapping_sub(FIRST_ID);
        if usize::from(index) < BUTTONS {
            (shared.clicked)(usize::from(index));
            return LRESULT(0);
        }
    }
    if message == shared.created_message {
        shared.created.set(true);
    }
    if message == WM_NCDESTROY {
        remove(hwnd, &shared);
    }
    // SAFETY: called from a subclass procedure with its own arguments.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}
