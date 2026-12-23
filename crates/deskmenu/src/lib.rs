//! 「新建栅栏」 in Windows' desktop menu, for the Store edition: a package cannot write the
//! registry key that the other editions have there (`platform::desktop_verb`), it can only
//! declare a command (packaging/msix/AppxManifest.xml), which Windows loads into a helper
//! process of its own. Windows asks the command at every right-click beside the files of a
//! folder, the desktop or a folder window. Its row shows on the desktop alone and while PecoFence
//! keeps the window that this file looks for (`app::desktop_menu`); a click posts to that window.
#![allow(non_snake_case, clippy::missing_safety_doc)]

use core::ffi::c_void;
use core::ptr::null_mut;
use windows_core::{GUID, HRESULT, Interface, PCWSTR, link, w};

type Raw = *mut c_void;

const S_OK: HRESULT = HRESULT(0);
const S_FALSE: HRESULT = HRESULT(1);
const E_NOTIMPL: HRESULT = HRESULT(0x8000_4001_u32 as i32);
const E_FAIL: HRESULT = HRESULT(0x8000_4005_u32 as i32);
const CLASS_E_CLASSNOTAVAILABLE: HRESULT = HRESULT(0x8004_0111_u32 as i32);

/// The command's class: the manifest has the same number.
const CLSID: GUID = GUID::from_u128(0x8f6b1d3c_52e4_4a7b_9c0e_7d1a65c2f04b);
/// The class of PecoFence's window (`MENU_CLASS` in `app::desktop_menu`). Its title is the
/// row's text, WM_APP says that the row was chosen.
const MENU_CLASS: PCWSTR = w!("PecoFence.DesktopMenu");
const WM_APP: u32 = 0x8000;
const ECS_ENABLED: u32 = 0;
const ECS_HIDDEN: u32 = 2;

windows_core::interface_decl! {
    unsafe trait IExplorerCommand(IExplorerCommand_Vtbl, IExplorerCommand_Impl) : windows_core::IUnknown
        = 0xa08ce4d0_fa25_44ab_b57c_c7b1c323e0b9
    {
        unsafe fn GetTitle(&self, items: Raw, title: *mut *mut u16) -> HRESULT;
        unsafe fn GetIcon(&self, items: Raw, icon: *mut *mut u16) -> HRESULT;
        unsafe fn GetToolTip(&self, items: Raw, tip: *mut *mut u16) -> HRESULT;
        unsafe fn GetCanonicalName(&self, name: *mut GUID) -> HRESULT;
        unsafe fn GetState(&self, items: Raw, slow: i32, state: *mut u32) -> HRESULT;
        unsafe fn Invoke(&self, items: Raw, bind: Raw) -> HRESULT;
        unsafe fn GetFlags(&self, flags: *mut u32) -> HRESULT;
        unsafe fn EnumSubCommands(&self, commands: *mut Raw) -> HRESULT;
    }
}
windows_core::interface_decl! {
    unsafe trait IClassFactory(IClassFactory_Vtbl, IClassFactory_Impl) : windows_core::IUnknown
        = 0x00000001_0000_0000_c000_000000000046
    {
        unsafe fn CreateInstance(&self, outer: Raw, iid: *const GUID, object: *mut Raw) -> HRESULT;
        unsafe fn LockServer(&self, lock: i32) -> HRESULT;
    }
}

link!("user32.dll" "system" fn FindWindowW(class: PCWSTR, title: PCWSTR) -> Raw);
link!("user32.dll" "system" fn GetWindowTextW(window: Raw, text: *mut u16, len: i32) -> i32);
link!("user32.dll" "system" fn GetForegroundWindow() -> Raw);
link!("user32.dll" "system" fn GetShellWindow() -> Raw);
link!("user32.dll" "system" fn GetWindowThreadProcessId(window: Raw, process: *mut u32) -> u32);
link!("user32.dll" "system" fn AllowSetForegroundWindow(process: u32) -> i32);
link!("user32.dll" "system" fn PostMessageW(window: Raw, message: u32, w: usize, l: isize) -> i32);
link!("shlwapi.dll" "system" fn SHStrDupW(text: PCWSTR, copy: *mut *mut u16) -> HRESULT);
link!("kernel32.dll" "system" fn GetModuleHandleExW(flags: u32, inside: Raw, module: *mut Raw) -> i32);
link!("kernel32.dll" "system" fn GetModuleFileNameW(module: Raw, path: *mut u16, len: u32) -> u32);

/// PecoFence's window: there while it runs with the setting on.
fn pecofence() -> Option<Raw> {
    // SAFETY: a static class name, and null for "any title".
    let window = unsafe { FindWindowW(MENU_CLASS, PCWSTR::null()) };
    (!window.is_null()).then_some(window)
}

/// The menu is the desktop's: the window in front is the desktop, or the menu itself when that is
/// already up, and both are of the desktop's own thread. A folder window and its menu have
/// another one. (Windows 11 says nothing about the place: no items, and a site that must not be
/// asked during this call.)
fn on_the_desktop() -> bool {
    // SAFETY: calls without pointers of ours; a null window has thread 0.
    unsafe {
        let desktop = GetWindowThreadProcessId(GetShellWindow(), null_mut());
        desktop != 0 && desktop == GetWindowThreadProcessId(GetForegroundWindow(), null_mut())
    }
}

/// The icon the other editions' row has: `pecofence.exe` beside this DLL.
fn icon() -> Option<Vec<u16>> {
    const FROM_ADDRESS_UNCHANGED_REFCOUNT: u32 = 4 | 2;
    let mut path = [0u16; 1024];
    // SAFETY: an address inside this DLL, and buffers that outlive the calls.
    let len = unsafe {
        let mut module = null_mut();
        let inside = DllCanUnloadNow as *const () as Raw;
        GetModuleHandleExW(FROM_ADDRESS_UNCHANGED_REFCOUNT, inside, &mut module);
        GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) as usize
    };
    let folder = path[..len].iter().rposition(|&c| c == u16::from(b'\\'))?;
    let exe = "pecofence.exe,0\0".encode_utf16();
    Some(path[..=folder].iter().copied().chain(exe).collect())
}

pub struct Command;
windows_core::implement_decl! { impl Command as pub Command_Impl: [IExplorerCommand] }

impl IExplorerCommand_Impl for Command_Impl {
    unsafe fn GetTitle(&self, _: Raw, title: *mut *mut u16) -> HRESULT {
        let mut text = [0u16; 128];
        // SAFETY: Windows' out-pointer, and a buffer with room for the NUL that is always written.
        unsafe {
            *title = null_mut();
            let Some(window) = pecofence() else {
                return E_FAIL;
            };
            GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32);
            SHStrDupW(PCWSTR(text.as_ptr()), title)
        }
    }

    unsafe fn GetIcon(&self, _: Raw, icon_place: *mut *mut u16) -> HRESULT {
        // SAFETY: Windows' out-pointer, and a NUL-terminated string.
        unsafe {
            *icon_place = null_mut();
            icon().map_or(E_FAIL, |icon| SHStrDupW(PCWSTR(icon.as_ptr()), icon_place))
        }
    }

    unsafe fn GetToolTip(&self, _: Raw, tip: *mut *mut u16) -> HRESULT {
        // SAFETY: Windows' out-pointer.
        unsafe { *tip = null_mut() };
        E_NOTIMPL
    }

    unsafe fn GetCanonicalName(&self, name: *mut GUID) -> HRESULT {
        // SAFETY: Windows' out-pointer.
        unsafe { *name = CLSID };
        S_OK
    }

    unsafe fn GetState(&self, _: Raw, _: i32, state: *mut u32) -> HRESULT {
        let shown = pecofence().is_some() && on_the_desktop();
        // SAFETY: Windows' out-pointer.
        unsafe { *state = if shown { ECS_ENABLED } else { ECS_HIDDEN } };
        S_OK
    }

    unsafe fn Invoke(&self, _: Raw, _: Raw) -> HRESULT {
        let Some(window) = pecofence() else {
            return E_FAIL;
        };
        let mut process = 0;
        // SAFETY: a window of another process, which may be gone by now: then the calls fail.
        unsafe {
            GetWindowThreadProcessId(window, &mut process);
            // The new fence's name box takes the keyboard.
            AllowSetForegroundWindow(process);
            match PostMessageW(window, WM_APP, 0, 0) {
                0 => E_FAIL,
                _ => S_OK,
            }
        }
    }

    unsafe fn GetFlags(&self, flags: *mut u32) -> HRESULT {
        // SAFETY: Windows' out-pointer.
        unsafe { *flags = 0 };
        S_OK
    }

    unsafe fn EnumSubCommands(&self, commands: *mut Raw) -> HRESULT {
        // SAFETY: Windows' out-pointer.
        unsafe { *commands = null_mut() };
        E_NOTIMPL
    }
}

pub struct Factory;
windows_core::implement_decl! { impl Factory as pub Factory_Impl: [IClassFactory] }

impl IClassFactory_Impl for Factory_Impl {
    unsafe fn CreateInstance(&self, _: Raw, iid: *const GUID, object: *mut Raw) -> HRESULT {
        let command: IExplorerCommand = Command.into();
        // SAFETY: Windows' id and out-pointer.
        unsafe { command.query(iid, object) }
    }

    unsafe fn LockServer(&self, _: i32) -> HRESULT {
        S_OK
    }
}

/// Windows asks for the command here.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    iid: *const GUID,
    object: *mut Raw,
) -> HRESULT {
    // SAFETY: Windows' ids and out-pointer.
    unsafe {
        *object = null_mut();
        if *class != CLSID {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory.into();
        factory.query(iid, object)
    }
}

/// The helper process keeps the DLL until it ends, a few seconds after the last menu.
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}
