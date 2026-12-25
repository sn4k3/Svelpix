//! The COM object Explorer creates for each context menu.
//!
//! A static registry menu and `IExplorerCommand` both stop at 16 entries in
//! total, so this is a classic `IContextMenu` handler that adds its own
//! submenus. It runs inside Explorer: every entry point catches panics, and
//! any problem means no menu.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt as _;
use std::panic::{AssertUnwindSafe, catch_unwind};

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_NOTIMPL, E_POINTER,
    E_UNEXPECTED, HINSTANCE, HMODULE, S_FALSE,
};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, HBITMAP, SelectObject,
};
use windows::Win32::System::Com::{CoTaskMemFree, IClassFactory, IClassFactory_Impl, IDataObject};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW,
};
use windows::Win32::System::Registry::HKEY;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    CMF_DEFAULTONLY, CMINVOKECOMMANDINFO, IContextMenu, IContextMenu_Impl, IShellExtInit,
    IShellExtInit_Impl, IShellItemArray, SHCreateShellItemArrayFromDataObject, SIGDN_FILESYSPATH,
    ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DI_NORMAL, DestroyIcon, DestroyMenu, DrawIconEx,
    GetMenuItemCount, GetSystemMetrics, HICON, HMENU, IMAGE_ICON, InsertMenuItemW, LR_DEFAULTCOLOR,
    LoadImageW, MENUITEMINFOW, MF_SEPARATOR, MIIM_BITMAP, MIIM_ID, MIIM_STRING, MIIM_SUBMENU,
    SM_CXSMICON, SW_SHOWNORMAL,
};
use windows::core::{
    BOOL, Error, GUID, HRESULT, HSTRING, IUnknown, Interface as _, PCWSTR, PSTR, PWSTR, Ref,
    Result, implement, w,
};

use crate::{Entry, Icon, Menu, REQUEST_ARG, Request};

/// [`crate::registration::CLSID`].
static CLSID: GUID = GUID::from_u128(0x7e1c5b0a_3f0d_4c8e_a1b6_52d94e0f7c31);

/// A panic must not unwind into Explorer.
fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(E_UNEXPECTED.into()))
}

/// Bitmaps shown in the menu; freed with the handler, after the menu.
#[derive(Default)]
struct Bitmaps(Vec<(Icon, HBITMAP)>);

impl Drop for Bitmaps {
    fn drop(&mut self) {
        for (_, bitmap) in &self.0 {
            // SAFETY: created by `render_icon` and owned only by this list.
            let _ = unsafe { DeleteObject((*bitmap).into()) };
        }
    }
}

impl Bitmaps {
    fn get(&mut self, icon: Icon) -> Option<HBITMAP> {
        if let Some((_, bitmap)) = self.0.iter().find(|(i, _)| *i == icon) {
            return Some(*bitmap);
        }
        let bitmap = render_icon(icon).ok()?;
        self.0.push((icon, bitmap));
        Some(bitmap)
    }
}

/// This DLL, whose resources hold the icons.
fn module() -> Result<HMODULE> {
    let mut module = HMODULE::default();
    // SAFETY: with FROM_ADDRESS the name is any address inside the module,
    // here a static of this DLL; the reference count is left unchanged.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR((&raw const CLSID).cast()),
            &mut module,
        )?;
    }
    Ok(module)
}

/// Draw an icon into a 32-bit bitmap with alpha, as menus expect.
fn render_icon(icon: Icon) -> Result<HBITMAP> {
    // SAFETY: plain GDI calls on handles created here. The icon and the
    // device context are released before returning, and the bitmap is
    // deselected first; on failure it is deleted, else the caller owns it.
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON);
        let handle = LoadImageW(
            Some(HINSTANCE::from(module()?)),
            PCWSTR(icon as usize as *const u16),
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        )?;
        let handle = HICON(handle.0);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let result = bitmap.and_then(|bitmap| {
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            let drawn = DrawIconEx(dc, 0, 0, handle, size, size, 0, None, DI_NORMAL);
            SelectObject(dc, previous);
            let _ = DeleteDC(dc);
            if drawn.is_err() {
                let _ = DeleteObject(bitmap.into());
            }
            drawn.map(|()| bitmap)
        });
        let _ = DestroyIcon(handle);
        result
    }
}

/// `&` marks an access key in menus; double it to show it.
fn escape(title: &str) -> String {
    title.replace('&', "&&")
}

/// Insert `entry` at `position` of `menu`, with command ids from `first`.
/// `commands` collects the commands in id order.
fn insert(
    menu: HMENU,
    position: u32,
    entry: &Entry,
    ids: (u32, u32),
    commands: &mut Vec<serde_json::Value>,
    bitmaps: &mut Bitmaps,
) -> Result<()> {
    let title = HSTRING::from(escape(&entry.title));
    let mut item = MENUITEMINFOW {
        cbSize: size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_STRING | MIIM_ID,
        dwTypeData: PWSTR(title.as_ptr().cast_mut()),
        ..Default::default()
    };
    if let Some(bitmap) = entry.icon.and_then(|icon| bitmaps.get(icon)) {
        item.fMask |= MIIM_BITMAP;
        item.hbmpItem = bitmap;
    }
    if entry.children.is_empty() {
        let (first, last) = ids;
        let id = first + commands.len() as u32;
        if id > last {
            return Err(E_FAIL.into());
        }
        item.wID = id;
        commands.push(entry.command.clone());
        // SAFETY: `item` and the title it points to outlive the call.
        return unsafe { InsertMenuItemW(menu, position, true, &item) };
    }
    // SAFETY: the submenu is destroyed here on failure; once inserted, the
    // parent menu owns it. `item` and its title outlive the call.
    unsafe {
        let submenu = CreatePopupMenu()?;
        let filled = entry
            .children
            .iter()
            .try_for_each(|child| {
                if child.separator {
                    AppendMenuW(submenu, MF_SEPARATOR, 0, None)?;
                }
                let end = GetMenuItemCount(Some(submenu)) as u32;
                insert(submenu, end, child, ids, commands, bitmaps)
            })
            .and_then(|()| {
                item.fMask = (item.fMask & !MIIM_ID) | MIIM_SUBMENU;
                item.hSubMenu = submenu;
                InsertMenuItemW(menu, position, true, &item)
            });
        if filled.is_err() {
            let _ = DestroyMenu(submenu);
        }
        filled
    }
}

/// File system path of item `index`; `None` for virtual items.
fn item_path(items: &IShellItemArray, index: u32) -> Option<OsString> {
    // SAFETY: the returned string is a NUL-terminated CoTaskMem allocation,
    // copied before it is freed once.
    unsafe {
        let name = items
            .GetItemAt(index)
            .ok()?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .ok()?;
        let path = OsString::from_wide(name.as_wide());
        CoTaskMemFree(Some(name.0.cast()));
        Some(path)
    }
}

#[implement(IContextMenu, IShellExtInit)]
#[derive(Default)]
struct Handler {
    items: RefCell<Option<IShellItemArray>>,
    menu: RefCell<Option<Menu>>,
    commands: RefCell<Vec<serde_json::Value>>,
    bitmaps: RefCell<Bitmaps>,
}

impl IShellExtInit_Impl for Handler_Impl {
    fn Initialize(
        &self,
        _folder: *const ITEMIDLIST,
        data: Ref<IDataObject>,
        _class: HKEY,
    ) -> Result<()> {
        guard(|| {
            // SAFETY: `data` is a live interface for the duration of the call.
            let items = unsafe { SHCreateShellItemArrayFromDataObject(data.ok()?)? };
            *self.items.borrow_mut() = Some(items);
            Ok(())
        })
    }
}

impl IContextMenu_Impl for Handler_Impl {
    fn QueryContextMenu(
        &self,
        menu: HMENU,
        position: u32,
        first: u32,
        last: u32,
        flags: u32,
    ) -> HRESULT {
        let added = guard(|| {
            if flags & CMF_DEFAULTONLY != 0 {
                return Ok(0);
            }
            // The first item stands for the selection: it can be huge.
            let usable = self
                .items
                .borrow()
                .as_ref()
                .is_some_and(|items| item_path(items, 0).is_some());
            let Some(saved) = crate::folder().and_then(|f| Menu::load(&f)).ok() else {
                return Ok(0);
            };
            if !usable || !saved.program.is_file() {
                return Ok(0);
            }
            let mut commands = Vec::new();
            insert(
                menu,
                position,
                &saved.root,
                (first, last),
                &mut commands,
                &mut self.bitmaps.borrow_mut(),
            )?;
            let count = commands.len();
            *self.commands.borrow_mut() = commands;
            *self.menu.borrow_mut() = Some(saved);
            Ok(count)
        });
        // The number of ids used, as a success code; a failure adds nothing.
        HRESULT(added.unwrap_or(0) as i32)
    }

    fn InvokeCommand(&self, info: *const CMINVOKECOMMANDINFO) -> Result<()> {
        guard(|| {
            // SAFETY: Explorer passes a valid structure; null is refused.
            let info = unsafe { info.as_ref() }.ok_or_else(|| Error::from(E_POINTER))?;
            // The low word is our command number; a pointer names a verb of
            // another handler.
            let index = info.lpVerb.0 as usize;
            if index >> 16 != 0 {
                return Err(E_FAIL.into());
            }
            let command = self
                .commands
                .borrow()
                .get(index)
                .cloned()
                .ok_or_else(|| Error::from(E_INVALIDARG))?;
            let menu = self.menu.borrow();
            let menu = menu.as_ref().ok_or_else(|| Error::from(E_FAIL))?;
            let items = self.items.borrow();
            let items = items.as_ref().ok_or_else(|| Error::from(E_FAIL))?;
            // SAFETY: plain call on a live interface.
            let count = unsafe { items.GetCount()? };
            let paths: Vec<_> = (0..count).filter_map(|i| item_path(items, i)).collect();
            let folder = crate::folder().map_err(Error::from)?;
            let request = Request {
                settings: menu.settings.clone(),
                command,
                paths,
            }
            .save(&folder)
            .map_err(Error::from)?;
            let program = HSTRING::from(menu.program.as_path());
            let arguments = HSTRING::from(format!("{REQUEST_ARG} \"{}\"", request.display()));
            // SAFETY: all strings are NUL-terminated and outlive the call.
            let started = unsafe {
                ShellExecuteW(
                    Some(info.hwnd),
                    w!("open"),
                    &program,
                    &arguments,
                    None,
                    SW_SHOWNORMAL,
                )
            };
            // Values up to 32 are errors; Windows has already shown them.
            if started.0 as usize <= 32 {
                let _ = std::fs::remove_file(request);
                return Err(E_FAIL.into());
            }
            Ok(())
        })
    }

    fn GetCommandString(
        &self,
        _id: usize,
        _kind: u32,
        _reserved: *const u32,
        _name: PSTR,
        _max: u32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        guard(|| {
            if outer.is_some() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let handler: IUnknown = Handler::default().into();
            // SAFETY: COM passes valid pointers for the id and the result.
            unsafe { handler.query(iid, object).ok() }
        })
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

/// COM entry point.
#[unsafe(no_mangle)]
extern "system" fn DllGetClassObject(
    class: *const GUID,
    iid: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    let result = guard(|| {
        if class.is_null() || iid.is_null() || object.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: checked for null above; COM passes valid pointers.
        unsafe {
            if *class != CLSID {
                return Err(CLASS_E_CLASSNOTAVAILABLE.into());
            }
            let factory: IUnknown = Factory.into();
            factory.query(iid, object).ok()
        }
    });
    result.map_or_else(|e| e.code(), |()| HRESULT(0))
}

/// The DLL stays loaded until Explorer exits. The file is a private copy
/// (see `registration`), so this blocks neither updates nor uninstalls.
#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMenuItemID, GetMenuStringW, GetSubMenu, MF_BYPOSITION,
    };

    use super::*;

    fn entry(title: &str, children: Vec<Entry>) -> Entry {
        Entry {
            title: title.into(),
            icon: Some(Icon::Compress),
            separator: false,
            command: title.into(),
            children,
        }
    }

    #[test]
    fn class_id_matches_the_registration() {
        assert_eq!(
            format!("{{{CLSID:?}}}"),
            crate::registration::CLSID.to_owned()
        );
    }

    #[test]
    fn large_nested_menus_are_complete_and_ids_match_commands() -> Result<()> {
        let group = |g: usize| {
            let items = (0..30).map(|i| entry(&format!("{g} & {i}"), vec![]));
            entry(&format!("group {g}"), items.collect())
        };
        let root = entry("root", (0..10).map(group).collect());
        let mut commands = Vec::new();
        let mut bitmaps = Bitmaps::default();
        // SAFETY: menu handles created and destroyed in this test.
        unsafe {
            let menu = CreatePopupMenu()?;
            insert(menu, 0, &root, (100, 5000), &mut commands, &mut bitmaps)?;
            assert_eq!(commands.len(), 300);
            assert_eq!(bitmaps.0.len(), 1, "one bitmap per icon, shared");
            let groups = GetSubMenu(menu, 0);
            assert_eq!(GetMenuItemCount(Some(groups)), 10);
            let last = GetSubMenu(groups, 9);
            assert_eq!(GetMenuItemCount(Some(last)), 30);
            let id = GetMenuItemID(last, 29);
            assert_eq!(commands[(id - 100) as usize], "9 & 29");
            let mut text = [0_u16; 32];
            let n = GetMenuStringW(last, 29, Some(&mut text), MF_BYPOSITION);
            assert_eq!(String::from_utf16_lossy(&text[..n as usize]), "9 && 29");
            DestroyMenu(menu)?;

            // Too few ids: nothing is left behind in the menu.
            let menu = CreatePopupMenu()?;
            commands.clear();
            assert!(insert(menu, 0, &root, (1, 10), &mut commands, &mut bitmaps).is_err());
            assert_eq!(GetMenuItemCount(Some(menu)), 0);
            DestroyMenu(menu)
        }
    }

    #[test]
    fn separators_use_no_command_id() -> Result<()> {
        let mut second = entry("b", vec![]);
        second.separator = true;
        let root = entry("root", vec![entry("a", vec![]), second]);
        let mut commands = Vec::new();
        let mut bitmaps = Bitmaps::default();
        // SAFETY: the menu handle is created and destroyed in this test.
        unsafe {
            let menu = CreatePopupMenu()?;
            insert(menu, 0, &root, (100, 200), &mut commands, &mut bitmaps)?;
            let items = GetSubMenu(menu, 0);
            assert_eq!(GetMenuItemCount(Some(items)), 3);
            assert_eq!(GetMenuItemID(items, 0), 100);
            assert_eq!(GetMenuItemID(items, 2), 101);
            assert_eq!(commands, ["a", "b"]);
            DestroyMenu(menu)
        }
    }

    #[test]
    fn every_icon_is_embedded() {
        let mut bitmaps = Bitmaps::default();
        for icon in [
            Icon::App,
            Icon::Compress,
            Icon::Convert,
            Icon::Lossless,
            Icon::MaximumQuality,
            Icon::Balanced,
            Icon::HighCompression,
            Icon::MaximumCompression,
            Icon::Inspect,
            Icon::WebSharing,
        ] {
            assert!(bitmaps.get(icon).is_some(), "{icon:?}");
        }
    }

    #[test]
    fn panics_become_errors() {
        assert_eq!(
            guard(|| -> Result<()> { panic!("test") }).map_err(|e| e.code()),
            Err(E_UNEXPECTED)
        );
    }
}
