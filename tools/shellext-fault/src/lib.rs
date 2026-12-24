//! A shell extension for tests only: a context-menu handler and a copy hook that record every
//! call the shell makes into them and, on request, fault there, the way a broken extension of
//! another program does inside PecoFence (GitHub #167, #178).
//!
//! Beside the DLL:
//!   calls.log  one line per call: time, host program, process and thread id, entry point;
//!              QueryContextMenu's line also has the menu's flags and `windows=` with the
//!              version Windows tells an extension in that host (GetVersionExW)
//!   fault.txt  `<entry> [<wait ms>]`: that entry point waits and then reads from an address
//!              that is never mapped (an access violation), only inside pecofence.exe and its
//!              helper pecofence-shell.exe;
//!              `<entry> hang`: that entry point never returns
//!              `<entry> slow <ms>`: that entry point takes that long and then goes on as
//!              usual (a slow extension, feedback #251)
//!              `<entry> unload <ms> [<us>]`: for that long the entry point loads a copy of
//!              this DLL (`pf_shellext_spin.dll` beside it, made by the steps), runs a
//!              function of it for `us` microseconds (200), 48 calls deep, and unloads it
//!              again, over and over: an extension whose helper DLL comes and goes while
//!              the menu is built (feedback #276)
//!              `<entry> slow-once <ms>`: as `slow`, but only the first such call in a process
//!              (a handler that is slow while it loads its own parts)
//!   popup.txt  a number: the handler's entry is a submenu of that many entries with a
//!              separator after it, as the cascaded menu of an archiver (feedback #275);
//!              `<number> late`: the submenu holds one grey entry until it opens (Windows
//!              opens no empty submenu), none when WM_INITMENUPOPUP returns, and gets one
//!              every 100 ms from a timer after that, as 发送到 does
//!   drawn.txt  the handler's entry is one it draws itself (MFT_OWNERDRAW): with the content
//!              `text` it also has the text `PF drawn test`, otherwise no text at all
//!   print.txt  (any content) QueryContextMenu writes `PF print test` to standard output
//!              through the C runtime (`_write(1, ...)` of ucrtbase.dll), without a line end
//!   msgbox.txt (any content) InvokeCommand shows a message box `PF message box test` and
//!              returns when it is closed
//!   window.txt (any content) InvokeCommand opens a window with the title `PF stays` and returns
//!              at once: the window stays, served by the host's message loop, until it is
//!              closed (a command that leaves a window behind, as a wizard does)
//!   needs-window.txt  (any content) the handler's entry is there only when the handler finds
//!              the window the menu is for, where Microsoft Defender's extension looks for
//!              it: at its site (IObjectWithSite; the site's IOleWindow::GetWindow), else the
//!              calling thread's active window. The entry's text says which and that
//!              window's scale: `PF window test (site 96)`, `PF window test (active 144)`.
//!              Without a window QueryContextMenu adds nothing and writes why; SetSite
//!              writes a line too
//!   pictures.txt  (any content) three more entries whose pictures are given the ways real
//!              extensions give them: `PF picture item 16` and `PF picture item 32` (the
//!              entry's own bitmap, of that size at any scale) and `PF picture marks` (no
//!              bitmap of its own, the two check mark bitmaps hold a 16 x 16 picture, as
//!              Windows' 「共享」 and Defender's entry have theirs)
//!   invoke-info.txt  (any content) InvokeCommand also writes a line `InvokeInfo` with what
//!              the host passed: size, flags, window class, directory, show command, point
//!   refuse.txt  (any content) the copy hook refuses every copy and move of a folder and
//!              writes the destination into this file, as FileZilla's and WinSCP's do to
//!              learn where a drag ended
//!   command.txt  how the menu command (below) answers when Windows asks for its state
//!              without leave to be slow: `refuse-fast` fails (as the packaged command of
//!              an archiver does to stay out of Explorer's classic menu), `pending-fast`
//!              `pending-slow` and `pending-hidden` answer E_PENDING; with leave to be
//!              slow it is there, after 1.5 s with `pending-slow`, and with
//!              `pending-hidden` it says after 1.5 s that it is hidden
//! Entry points: DllMain (while the DLL is loaded), DllGetClassObject, Initialize,
//! QueryContextMenu, GetCommandString, HandleMenuMsg (IContextMenu2 and 3: a submenu that
//! opens, an entry that is measured or drawn, a key in the menu), InvokeCommand, CopyCallback.
//!
//! Registered per user by the steps that use it (HKCU\Software\Classes\CLSID\{CLSID} with
//! InprocServer32, and a `shellex\ContextMenuHandlers` / `shellex\CopyHookHandlers` entry),
//! and removed by them again.
//!
//! A second class, {7C0F1E5B-51B6-4E0C-9C55-70F5C0F3A167}, is a menu command of the newer
//! kind (IExplorerCommand) as a packaged program registers it: `package/AppxManifest.xml`
//! declares it for every file and folder (windows.fileExplorerContextMenus), and the steps
//! register that manifest as a loose package for pf (tests/packaged-command.ps1; the box
//! needs developer mode, `run.sh --devmode`). Windows runs it in a helper process
//! (dllhost.exe). Its row is `PF command test`; every question for its state is a line
//! `CommandState` in calls.log, a click on the row a line `CommandInvoke`. Only a packaged
//! command is asked without leave to be slow: one under a `shell\<verb>` key with
//! `ExplorerCommandHandler` is asked with leave whatever the menu's flags. The class answers
//! to every other first group ({xxxxxxxx-51B6-4E0C-9C55-70F5C0F3A167}), so that the steps can
//! register several such programs, each with a process of its own.

#![allow(non_snake_case, clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

type Hresult = i32;
const S_OK: Hresult = 0;
const S_FALSE: Hresult = 1;
const E_NOTIMPL: Hresult = 0x8000_4001u32 as i32;
const E_NOINTERFACE: Hresult = 0x8000_4002u32 as i32;
const E_FAIL: Hresult = 0x8000_4005u32 as i32;
const E_PENDING: Hresult = 0x8000_000Au32 as i32;
const CLASS_E_CLASSNOTAVAILABLE: Hresult = 0x8004_0111u32 as i32;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Guid(u32, u16, u16, [u8; 8]);

/// The shell's own interface ids all end in C000-000000000046.
const fn ole(first: u32) -> Guid {
    Guid(first, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46])
}
const IID_UNKNOWN: Guid = ole(0x0000_0000);
const IID_CLASS_FACTORY: Guid = ole(0x0000_0001);
const IID_SHELL_EXT_INIT: Guid = ole(0x0002_14E8);
const IID_CONTEXT_MENU: Guid = ole(0x0002_14E4);
const IID_CONTEXT_MENU2: Guid = ole(0x0002_14F4);
/// {BCFCE0A0-EC17-11D0-8D10-00A0C90F2719}
const IID_CONTEXT_MENU3: Guid = Guid(
    0xBCFC_E0A0,
    0xEC17,
    0x11D0,
    [0x8D, 0x10, 0x00, 0xA0, 0xC9, 0x0F, 0x27, 0x19],
);
const IID_COPY_HOOK_W: Guid = ole(0x0002_14FC);
const IID_OLE_WINDOW: Guid = ole(0x0000_0114);
/// IObjectWithSite, {FC4801A3-2BA9-11CF-A229-00AA003D7352}
const IID_OBJECT_WITH_SITE: Guid = Guid(
    0xFC48_01A3,
    0x2BA9,
    0x11CF,
    [0xA2, 0x29, 0x00, 0xAA, 0x00, 0x3D, 0x73, 0x52],
);
/// {7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}
const CLSID_FAULT: Guid = Guid(
    0x7C0F_1E5A,
    0x51B6,
    0x4E0C,
    [0x9C, 0x55, 0x70, 0xF5, 0xC0, 0xF3, 0xA1, 0x67],
);

/// {7C0F1E5B-51B6-4E0C-9C55-70F5C0F3A167}
const CLSID_COMMAND: Guid = Guid(
    0x7C0F_1E5B,
    0x51B6,
    0x4E0C,
    [0x9C, 0x55, 0x70, 0xF5, 0xC0, 0xF3, 0xA1, 0x67],
);
/// IExplorerCommand, {A08CE4D0-FA25-44AB-B57C-C7B1C323E0B9}
const IID_EXPLORER_COMMAND: Guid = Guid(
    0xA08C_E4D0,
    0xFA25,
    0x44AB,
    [0xB5, 0x7C, 0xC7, 0xB1, 0xC3, 0x23, 0xE0, 0xB9],
);

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemAlloc(bytes: usize) -> *mut c_void;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleFileNameW(module: isize, buffer: *mut u16, size: u32) -> u32;
    fn GetVersionExW(info: *mut u32) -> i32;
    fn GetCurrentThreadId() -> u32;
    fn LoadLibraryW(name: *const u16) -> isize;
    fn FreeLibrary(module: isize) -> i32;
    fn GetProcAddress(module: isize, name: *const u8) -> Option<unsafe extern "system" fn(u32)>;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn GetClassNameW(window: isize, buffer: *mut u16, size: i32) -> i32;
    fn GetActiveWindow() -> isize;
    fn GetDpiForWindow(window: isize) -> u32;
    fn InsertMenuW(menu: isize, position: u32, flags: u32, id: usize, text: *const u16) -> i32;
    fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
    fn CreatePopupMenu() -> isize;
    fn InsertMenuItemW(menu: isize, item: u32, by_position: i32, info: *const MenuItemInfo) -> i32;
    fn GetMenuItemCount(menu: isize) -> i32;
    fn DeleteMenu(menu: isize, position: u32, flags: u32) -> i32;
    fn SetTimer(window: isize, id: usize, ms: u32, f: TimerFn) -> usize;
    fn KillTimer(window: isize, id: usize) -> i32;
    fn FillRect(dc: isize, rect: *const [i32; 4], brush: isize) -> i32;
    fn GetSysColorBrush(index: i32) -> isize;
    fn MessageBoxW(owner: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: isize, module: isize, param: *const c_void) -> isize;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateDIBSection(dc: isize, info: *const BitmapHeader, usage: u32, bits: *mut *mut u8, section: isize, offset: u32) -> isize;
}

/// BITMAPINFOHEADER.
#[repr(C)]
struct BitmapHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    image_size: u32,
    x_per_meter: i32,
    y_per_meter: i32,
    colours: u32,
    important: u32,
}

type TimerFn = unsafe extern "system" fn(isize, u32, usize, u32);

/// MENUITEMINFOW.
#[repr(C)]
struct MenuItemInfo {
    size: u32,
    mask: u32,
    kind: u32,
    state: u32,
    id: u32,
    sub_menu: isize,
    checked: isize,
    unchecked: isize,
    data: usize,
    text: *const u16,
    text_len: u32,
    bitmap: isize,
}

/// The `late` submenu of the menu built last, the id of its first entry and how many it gets.
static LATE_SUB: AtomicIsize = AtomicIsize::new(0);
static LATE_FIRST: AtomicU32 = AtomicU32::new(0);
static LATE_WANT: AtomicU32 = AtomicU32::new(0);
/// The `late` submenu still holds its grey entry: it has not opened yet.
static LATE_WAITS: AtomicBool = AtomicBool::new(false);
/// `slow-once` has had its one slow call in this process.
static SLOW_ONCE: AtomicBool = AtomicBool::new(false);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// This DLL's module handle, from `DllMain`.
static MODULE: AtomicIsize = AtomicIsize::new(0);

/// The folder of this DLL: `calls.log` and `fault.txt` are there.
fn folder() -> PathBuf {
    let mut name = [0u16; 520];
    // SAFETY: buffer of the stated length.
    let n = unsafe { GetModuleFileNameW(MODULE.load(Ordering::Relaxed), name.as_mut_ptr(), 520) };
    let path = PathBuf::from(String::from_utf16_lossy(&name[..n as usize]));
    path.parent().map(PathBuf::from).unwrap_or_default()
}

/// The program this DLL is loaded into, lower case (`pecofence.exe`, `explorer.exe`).
fn host() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
        .unwrap_or_default()
}

fn log(entry: &str, detail: &str) {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    // SAFETY: plain FFI call.
    let thread = unsafe { GetCurrentThreadId() };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder().join("calls.log"))
    {
        let _ = writeln!(
            file,
            "ms={ms} host={} pid={} tid={thread} {entry} {detail}",
            host(),
            std::process::id()
        );
    }
}

/// Records the call; faults here when `fault.txt` names this entry point and the host is
/// PecoFence or its shell helper (Explorer and every other program on the test box stay
/// unharmed).
fn enter(entry: &str, detail: &str) {
    log(entry, detail);
    let Ok(text) = std::fs::read_to_string(folder().join("fault.txt")) else {
        return;
    };
    let mut words = text.split_whitespace();
    let ours = matches!(host().as_str(), "pecofence.exe" | "pecofence-shell.exe");
    if words.next() != Some(entry) || !ours {
        return;
    }
    let wait = words.next();
    if wait == Some("hang") {
        log(entry, "hanging now");
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    if wait == Some("unload") {
        // For that long: a copy of this DLL under another name is loaded, a function of it
        // runs for a moment and the copy is unloaded again, as an extension that loads a
        // helper DLL for one call does.
        let ms = words.next().and_then(|w| w.parse::<u64>().ok()).unwrap_or(0);
        let spin_us = words.next().and_then(|w| w.parse::<u32>().ok()).unwrap_or(200);
        let helper: Vec<u16> = folder()
            .join("pf_shellext_spin.dll")
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        let mut rounds = 0u32;
        while std::time::Instant::now() < end {
            // SAFETY: plain FFI calls; the name ends with a zero.
            unsafe {
                let module = LoadLibraryW(helper.as_ptr());
                if module == 0 {
                    break;
                }
                if let Some(spin) = GetProcAddress(module, c"pf_spin".as_ptr().cast()) {
                    spin(spin_us);
                }
                FreeLibrary(module);
            }
            rounds += 1;
        }
        log(entry, &format!("helper DLL loaded and unloaded {rounds} times in {ms} ms"));
        return;
    }
    if wait == Some("slow-once") && SLOW_ONCE.swap(true, Ordering::Relaxed) {
        return;
    }
    if wait == Some("slow") || wait == Some("slow-once") {
        let ms = words
            .next()
            .and_then(|w| w.parse::<u64>().ok())
            .unwrap_or(0);
        log(entry, &format!("taking {ms} ms"));
        std::thread::sleep(std::time::Duration::from_millis(ms));
        return;
    }
    if let Some(ms) = wait.and_then(|w| w.parse::<u64>().ok()) {
        log(entry, &format!("waiting {ms} ms before the fault"));
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    log(entry, "faulting now");
    // SAFETY: none, on purpose: the first 64 KB of the address space are never mapped, so
    // this read is an access violation, like the one in the report.
    unsafe { std::ptr::read_volatile(0x10 as *const u8) };
}

type This = *mut c_void;
type QueryFn = unsafe extern "system" fn(This, *const Guid, *mut *mut c_void) -> Hresult;
type CountFn = unsafe extern "system" fn(This) -> u32;

#[repr(C)]
struct UnknownVtbl {
    query: QueryFn,
    add_ref: CountFn,
    release: CountFn,
}
#[repr(C)]
struct FactoryVtbl {
    base: UnknownVtbl,
    create: unsafe extern "system" fn(This, This, *const Guid, *mut *mut c_void) -> Hresult,
    lock: unsafe extern "system" fn(This, i32) -> Hresult,
}
#[repr(C)]
struct InitVtbl {
    base: UnknownVtbl,
    initialize: unsafe extern "system" fn(This, *const c_void, This, isize) -> Hresult,
}
#[repr(C)]
struct MenuVtbl {
    base: UnknownVtbl,
    query_menu: unsafe extern "system" fn(This, isize, u32, u32, u32, u32) -> Hresult,
    invoke: unsafe extern "system" fn(This, *const InvokeInfo) -> Hresult,
    command_string: unsafe extern "system" fn(This, usize, u32, *mut u32, *mut u8, u32) -> Hresult,
    menu_msg: unsafe extern "system" fn(This, u32, usize, isize) -> Hresult,
    menu_msg2: unsafe extern "system" fn(This, u32, usize, isize, *mut isize) -> Hresult,
}
/// IObjectWithSite.
#[repr(C)]
struct SiteVtbl {
    base: UnknownVtbl,
    set_site: unsafe extern "system" fn(This, This) -> Hresult,
    get_site: QueryFn,
}
/// IOleWindow, as the handler calls it on its site.
#[repr(C)]
struct OleWindowVtbl {
    base: UnknownVtbl,
    get_window: unsafe extern "system" fn(This, *mut isize) -> Hresult,
    help: unsafe extern "system" fn(This, i32) -> Hresult,
}
#[repr(C)]
struct HookVtbl {
    base: UnknownVtbl,
    copy: unsafe extern "system" fn(This, isize, u32, u32, *const u16, u32, *const u16, u32) -> u32,
}
/// IExplorerCommand.
#[repr(C)]
struct CommandVtbl {
    base: UnknownVtbl,
    title: unsafe extern "system" fn(This, This, *mut *mut u16) -> Hresult,
    icon: unsafe extern "system" fn(This, This, *mut *mut u16) -> Hresult,
    tool_tip: unsafe extern "system" fn(This, This, *mut *mut u16) -> Hresult,
    canonical_name: unsafe extern "system" fn(This, *mut Guid) -> Hresult,
    state: unsafe extern "system" fn(This, This, i32, *mut u32) -> Hresult,
    invoke: unsafe extern "system" fn(This, This, This) -> Hresult,
    flags: unsafe extern "system" fn(This, *mut u32) -> Hresult,
    sub_commands: unsafe extern "system" fn(This, *mut *mut c_void) -> Hresult,
}
/// CMINVOKECOMMANDINFOEX; the fields after `icon` are there when `size` says so.
#[repr(C)]
struct InvokeInfo {
    size: u32,
    mask: u32,
    window: isize,
    verb: *const u8,
    parameters: *const u8,
    directory: *const u8,
    show: i32,
    hot_key: u32,
    icon: isize,
    title: *const u8,
    verb_w: *const u16,
    parameters_w: *const u16,
    directory_w: *const u16,
    title_w: *const u16,
    point: [i32; 2],
}

/// What the host passed to InvokeCommand, for `invoke-info.txt`.
unsafe fn invoke_info(info: *const InvokeInfo) -> String {
    // SAFETY: the shell hands a valid CMINVOKECOMMANDINFO of the size it states; the strings
    // are null-terminated where they are not null.
    unsafe {
        let i = &*info;
        let ansi = |p: *const u8| {
            if p.is_null() || (p as usize) >> 16 == 0 {
                return "(null)".to_string();
            }
            std::ffi::CStr::from_ptr(p.cast())
                .to_string_lossy()
                .into_owned()
        };
        let wide = |p: *const u16| {
            if p.is_null() || (p as usize) >> 16 == 0 {
                return "(null)".to_string();
            }
            let n = (0..).take_while(|&k| *p.add(k) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        };
        let mut class = [0u16; 64];
        let n = GetClassNameW(i.window, class.as_mut_ptr(), 64).max(0) as usize;
        let ex = i.size as usize >= std::mem::size_of::<InvokeInfo>();
        format!(
            "size={} mask={:#x} window={:#x} class={} directory=[{}] show={} hotkey={} directoryW=[{}] parametersW=[{}] point={:?}",
            i.size,
            i.mask,
            i.window,
            String::from_utf16_lossy(&class[..n]),
            ansi(i.directory),
            i.show,
            i.hot_key,
            if ex {
                wide(i.directory_w)
            } else {
                "(no EX)".into()
            },
            if ex {
                wide(i.parameters_w)
            } else {
                "(no EX)".into()
            },
            if ex { i.point } else { [0, 0] },
        )
    }
}

/// A COM object without state: only its vtable. They live for the whole process, so the
/// reference counts are constants.
#[repr(C)]
struct Object<V: 'static>(&'static V);
// SAFETY: the vtables hold function pointers only and never change.
unsafe impl<V> Sync for Object<V> {}

static FACTORY: Object<FactoryVtbl> = Object(&FactoryVtbl {
    base: UnknownVtbl {
        query: factory_query,
        add_ref: one,
        release: one,
    },
    create,
    lock,
});
static INIT: Object<InitVtbl> = Object(&InitVtbl {
    base: BASE,
    initialize,
});
static MENU: Object<MenuVtbl> = Object(&MenuVtbl {
    base: BASE,
    query_menu,
    invoke,
    command_string,
    menu_msg,
    menu_msg2,
});
static HOOK: Object<HookVtbl> = Object(&HookVtbl { base: BASE, copy });
static WITH_SITE: Object<SiteVtbl> = Object(&SiteVtbl {
    base: BASE,
    set_site,
    get_site,
});
/// The site the host gave last, with one reference held; 0 for none. One for the process:
/// the handler object has no state of its own.
static SITE: AtomicIsize = AtomicIsize::new(0);
static COMMAND_FACTORY: Object<FactoryVtbl> = Object(&FactoryVtbl {
    base: UnknownVtbl {
        query: command_factory_query,
        add_ref: one,
        release: one,
    },
    create: command_create,
    lock,
});
static COMMAND: Object<CommandVtbl> = Object(&CommandVtbl {
    base: UnknownVtbl {
        query: command_query,
        add_ref: one,
        release: one,
    },
    title: command_title,
    icon: command_no_text,
    tool_tip: command_no_text,
    canonical_name: command_name,
    state: command_state,
    invoke: command_invoke,
    flags: command_flags,
    sub_commands: command_sub_commands,
});
const BASE: UnknownVtbl = UnknownVtbl {
    query,
    add_ref: one,
    release: one,
};

unsafe extern "system" fn one(_: This) -> u32 {
    1
}

unsafe extern "system" fn factory_query(
    _: This,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    // SAFETY: COM hands valid pointers.
    unsafe {
        let known = *iid == IID_UNKNOWN || *iid == IID_CLASS_FACTORY;
        *out = if known {
            &FACTORY as *const _ as *mut c_void
        } else {
            std::ptr::null_mut()
        };
        if known { S_OK } else { E_NOINTERFACE }
    }
}

unsafe extern "system" fn query(_: This, iid: *const Guid, out: *mut *mut c_void) -> Hresult {
    // SAFETY: COM hands valid pointers.
    unsafe {
        let iid = *iid;
        *out = if iid == IID_UNKNOWN || iid == IID_SHELL_EXT_INIT {
            &INIT as *const _ as *mut c_void
        } else if iid == IID_CONTEXT_MENU || iid == IID_CONTEXT_MENU2 || iid == IID_CONTEXT_MENU3 {
            &MENU as *const _ as *mut c_void
        } else if iid == IID_COPY_HOOK_W {
            &HOOK as *const _ as *mut c_void
        } else if iid == IID_OBJECT_WITH_SITE {
            &WITH_SITE as *const _ as *mut c_void
        } else {
            std::ptr::null_mut()
        };
        if (*out).is_null() {
            E_NOINTERFACE
        } else {
            S_OK
        }
    }
}

unsafe extern "system" fn create(
    _: This,
    _outer: This,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    // SAFETY: forwards COM's pointers.
    unsafe { query(std::ptr::null_mut(), iid, out) }
}

unsafe extern "system" fn lock(_: This, _: i32) -> Hresult {
    S_OK
}

unsafe extern "system" fn initialize(
    _: This,
    _folder: *const c_void,
    _data: This,
    _key: isize,
) -> Hresult {
    enter("Initialize", "");
    S_OK
}

unsafe extern "system" fn set_site(_: This, site: This) -> Hresult {
    if folder().join("needs-window.txt").exists() {
        log("SetSite", if site.is_null() { "none" } else { "a site" });
    }
    // SAFETY: the host's site is a live COM object; the reference taken here is given back
    // when the next site (or none) comes.
    unsafe {
        if !site.is_null() {
            ((**(site as *mut *const UnknownVtbl)).add_ref)(site);
        }
        let old = SITE.swap(site as isize, Ordering::SeqCst) as This;
        if !old.is_null() {
            ((**(old as *mut *const UnknownVtbl)).release)(old);
        }
    }
    S_OK
}

unsafe extern "system" fn get_site(_: This, iid: *const Guid, out: *mut *mut c_void) -> Hresult {
    let site = SITE.load(Ordering::SeqCst) as This;
    // SAFETY: COM hands valid pointers; the site is held by a reference.
    unsafe {
        if site.is_null() {
            *out = std::ptr::null_mut();
            return E_FAIL;
        }
        ((**(site as *mut *const UnknownVtbl)).query)(site, iid, out)
    }
}

/// The window the menu is for, looked for where Microsoft Defender's extension looks: the
/// site's window, else the calling thread's active window. 0 with "active" when neither is.
fn menu_window() -> (isize, &'static str) {
    let site = SITE.load(Ordering::SeqCst) as This;
    if !site.is_null() {
        // SAFETY: the site is held by a reference; its IOleWindow is released here.
        unsafe {
            let mut ole: *mut c_void = std::ptr::null_mut();
            let query = (**(site as *mut *const UnknownVtbl)).query;
            if query(site, &IID_OLE_WINDOW, &mut ole) == S_OK && !ole.is_null() {
                let vtbl = *(ole as *mut *const OleWindowVtbl);
                let mut window = 0isize;
                let hr = ((*vtbl).get_window)(ole, &mut window);
                ((*vtbl).base.release)(ole);
                if hr == S_OK && window != 0 {
                    return (window, "site");
                }
            }
        }
    }
    // SAFETY: plain FFI call.
    (unsafe { GetActiveWindow() }, "active")
}

/// A square picture of `side` pixels, 32 bits with alpha: a disc of the colour, soft at its
/// rim. Made anew at each call and never deleted: the menu does not own its bitmaps, and a
/// test's process is short-lived.
fn picture(side: i32, rgb: [u8; 3]) -> isize {
    let header = BitmapHeader {
        size: std::mem::size_of::<BitmapHeader>() as u32,
        width: side,
        height: -side,
        planes: 1,
        bits: 32,
        compression: 0,
        image_size: 0,
        x_per_meter: 0,
        y_per_meter: 0,
        colours: 0,
        important: 0,
    };
    let mut bits: *mut u8 = std::ptr::null_mut();
    // SAFETY: a DIB section of side * side pixels of 4 bytes, written inside its bounds.
    unsafe {
        let bitmap = CreateDIBSection(0, &header, 0, &mut bits, 0, 0);
        if bitmap == 0 || bits.is_null() {
            return 0;
        }
        let (centre, radius) = ((side - 1) as f32 / 2.0, side as f32 / 2.0 - 0.5);
        for y in 0..side {
            for x in 0..side {
                let d = ((x as f32 - centre).powi(2) + (y as f32 - centre).powi(2)).sqrt();
                let alpha = ((radius - d).clamp(0.0, 1.0) * 255.0) as u32;
                let at = bits.add(((y * side + x) * 4) as usize);
                // Blue, green, red, each premultiplied by the alpha.
                *at = (rgb[2] as u32 * alpha / 255) as u8;
                *at.add(1) = (rgb[1] as u32 * alpha / 255) as u8;
                *at.add(2) = (rgb[0] as u32 * alpha / 255) as u8;
                *at.add(3) = alpha as u8;
            }
        }
        bitmap
    }
}

/// The three entries of pictures.txt at `index`, with command ids from `first`; how many.
fn picture_rows(menu: isize, index: u32, first: u32) -> u32 {
    const MIIM_ID: u32 = 0x2;
    const MIIM_CHECKMARKS: u32 = 0x8;
    const MIIM_STRING: u32 = 0x40;
    const MIIM_BITMAP: u32 = 0x80;
    // Name, the entry's own bitmap, its two check mark bitmaps.
    let rows = [
        ("PF picture item 16", picture(16, [220, 40, 40]), 0),
        ("PF picture item 32", picture(32, [230, 150, 20]), 0),
        ("PF picture marks", 0, picture(16, [40, 90, 220])),
    ];
    for (k, (name, item, mark)) in rows.iter().enumerate() {
        let text = wide(name);
        let info = MenuItemInfo {
            size: std::mem::size_of::<MenuItemInfo>() as u32,
            mask: MIIM_ID | MIIM_STRING | MIIM_BITMAP | MIIM_CHECKMARKS,
            kind: 0,
            state: 0,
            id: first + k as u32,
            sub_menu: 0,
            checked: *mark,
            unchecked: *mark,
            data: 0,
            text: text.as_ptr(),
            text_len: 0,
            bitmap: *item,
        };
        // SAFETY: the shell's menu; the structure and its text outlive the call.
        unsafe { InsertMenuItemW(menu, index + k as u32, 1, &info) };
    }
    log("QueryContextMenu", "three entries with pictures");
    rows.len() as u32
}

unsafe extern "system" fn query_menu(
    _: This,
    menu: isize,
    index: u32,
    first: u32,
    _last: u32,
    flags: u32,
) -> Hresult {
    // `windows`: the version Windows tells this process (GetVersionExW): the real one only in
    // a program whose manifest names that Windows as supported, else 6.2.9200.
    let mut v = [0u32; 69];
    v[0] = 276;
    // SAFETY: an OSVERSIONINFOW of the size its first field says.
    unsafe { GetVersionExW(v.as_mut_ptr()) };
    enter(
        "QueryContextMenu",
        &format!("flags={flags:#x} windows={}.{}.{}", v[1], v[2], v[3]),
    );
    const CMF_DEFAULTONLY: u32 = 1;
    const MF_BYPOSITION: u32 = 0x400;
    if flags & CMF_DEFAULTONLY != 0 {
        return 0;
    }
    const MF_POPUP: u32 = 0x10;
    const MF_SEPARATOR: u32 = 0x800;
    if folder().join("print.txt").exists() {
        let text = b"PF print test";
        // SAFETY: ucrtbase.dll's `_write(int, const void*, unsigned)`, called as declared
        // there (one calling convention on x64), with a buffer of the stated length.
        let written = unsafe {
            let crt = LoadLibraryW(wide("ucrtbase.dll").as_ptr());
            GetProcAddress(crt, c"_write".as_ptr().cast()).map(|f| {
                type Write = unsafe extern "C" fn(i32, *const u8, u32) -> i32;
                let write = std::mem::transmute::<unsafe extern "system" fn(u32), Write>(f);
                write(1, text.as_ptr(), text.len() as u32)
            })
        };
        log("QueryContextMenu", &format!("printed to standard output: {written:?}"));
    }
    let popup = std::fs::read_to_string(folder().join("popup.txt")).unwrap_or_default();
    let late = popup.split_whitespace().nth(1) == Some("late");
    let entries = popup
        .split_whitespace()
        .next()
        .and_then(|t| t.parse::<u32>().ok())
        .filter(|n| (1..=64).contains(n));
    if let Some(entries) = entries {
        // SAFETY: the shell's menu and a submenu made here, which the shell's menu owns
        // from the insert on; the texts outlive the calls.
        unsafe {
            let sub = CreatePopupMenu();
            if late {
                LATE_SUB.store(sub, Ordering::Relaxed);
                LATE_FIRST.store(first, Ordering::Relaxed);
                LATE_WANT.store(entries, Ordering::Relaxed);
                LATE_WAITS.store(true, Ordering::Relaxed);
                // MF_GRAYED, with an id of this handler: Windows' menu object passes the message
                // that a submenu opens to the handler its first entry belongs to.
                AppendMenuW(sub, 1, first as usize, wide("PF popup loading").as_ptr());
            }
            for k in 0..if late { 0 } else { entries } {
                let text = wide(&format!("PF popup entry {}", k + 1));
                AppendMenuW(sub, 0, (first + k) as usize, text.as_ptr());
            }
            let text = wide("PF popup test");
            InsertMenuW(
                menu,
                index,
                MF_BYPOSITION | MF_POPUP,
                sub as usize,
                text.as_ptr(),
            );
            InsertMenuW(
                menu,
                index + 1,
                MF_BYPOSITION | MF_SEPARATOR,
                0,
                std::ptr::null(),
            );
        }
        log(
            "QueryContextMenu",
            &format!("a submenu of {entries} entries late={late}"),
        );
        return entries as Hresult;
    }
    if let Ok(drawn) = std::fs::read_to_string(folder().join("drawn.txt")) {
        const MIIM_ID: u32 = 0x2;
        const MIIM_STRING: u32 = 0x40;
        const MIIM_FTYPE: u32 = 0x100;
        const MFT_OWNERDRAW: u32 = 0x100;
        let with_text = drawn.trim() == "text";
        let text = wide("PF drawn test");
        let info = MenuItemInfo {
            size: std::mem::size_of::<MenuItemInfo>() as u32,
            mask: MIIM_ID | MIIM_FTYPE | if with_text { MIIM_STRING } else { 0 },
            kind: MFT_OWNERDRAW,
            state: 0,
            id: first,
            sub_menu: 0,
            checked: 0,
            unchecked: 0,
            data: 0,
            text: text.as_ptr(),
            text_len: 0,
            bitmap: 0,
        };
        // SAFETY: the shell's menu; the structure and its text outlive the call.
        let ok = unsafe { InsertMenuItemW(menu, index, 1, &info) };
        log("QueryContextMenu", &format!("an entry drawn here, text={with_text} inserted={ok}"));
        return 1;
    }
    // The entries with pictures take the ids after the entry's own and stand below it.
    let extra = if folder().join("pictures.txt").exists() {
        picture_rows(menu, index, first + 1)
    } else {
        0
    };
    if folder().join("needs-window.txt").exists() {
        let (window, from) = menu_window();
        if window == 0 {
            log(
                "QueryContextMenu",
                "no window at the site and no active window: no entry",
            );
            return if extra > 0 { (1 + extra) as Hresult } else { 0 };
        }
        // SAFETY: plain FFI call.
        let dpi = unsafe { GetDpiForWindow(window) };
        let text = wide(&format!("PF window test ({from} {dpi})"));
        // SAFETY: the shell's menu; the text outlives the call.
        unsafe { InsertMenuW(menu, index, MF_BYPOSITION, first as usize, text.as_ptr()) };
        log(
            "QueryContextMenu",
            &format!("an entry for the window from: {from}, dpi {dpi}"),
        );
        return (1 + extra) as Hresult;
    }
    let text = wide("PF fault test");
    // SAFETY: the shell's menu; the text outlives the call.
    unsafe { InsertMenuW(menu, index, MF_BYPOSITION, first as usize, text.as_ptr()) };
    // One command id used, and those of the entries with pictures.
    (1 + extra) as Hresult
}

unsafe extern "system" fn invoke(_: This, info: *const InvokeInfo) -> Hresult {
    // SAFETY: the shell hands a valid CMINVOKECOMMANDINFO.
    let verb = unsafe { (*info).verb } as usize;
    // A verb given by name is another handler's (the shell asks every handler in turn).
    if verb >> 16 != 0 {
        enter("InvokeCommand", "a verb by name");
        return E_FAIL;
    }
    if folder().join("invoke-info.txt").exists() {
        // SAFETY: as above.
        log("InvokeInfo", &unsafe { invoke_info(info) });
    }
    enter("InvokeCommand", &format!("command {verb}"));
    if folder().join("msgbox.txt").exists() {
        log("InvokeCommand", "message box opens");
        // SAFETY: the owner the host passed (or none); the texts outlive the call.
        let answer = unsafe {
            let (text, title) = (wide("PF message box test"), wide("PF fault test"));
            MessageBoxW((*info).window, text.as_ptr(), title.as_ptr(), 0)
        };
        log("InvokeCommand", &format!("message box closed answer={answer}"));
    }
    if folder().join("window.txt").exists() {
        const VISIBLE_OVERLAPPED: u32 = 0x10CF_0000; // WS_VISIBLE | WS_OVERLAPPEDWINDOW
        // SAFETY: plain call; the texts outlive it. The Static class leaves WM_CLOSE to Windows,
        // which destroys the window.
        let window = unsafe {
            let (class, title) = (wide("Static"), wide("PF stays"));
            // To the right of where the steps put their fences: a click on an icon must not land on it.
            CreateWindowExW(0, class.as_ptr(), title.as_ptr(), VISIBLE_OVERLAPPED, 980, 420, 360, 140, 0, 0, 0, std::ptr::null())
        };
        log("InvokeCommand", &format!("a window stays window={window:#x}"));
    }
    S_OK
}

unsafe extern "system" fn command_string(
    _: This,
    id: usize,
    kind: u32,
    _: *mut u32,
    _: *mut u8,
    _: u32,
) -> Hresult {
    enter("GetCommandString", &format!("command {id} kind={kind:#x}"));
    E_NOTIMPL
}

/// IContextMenu2::HandleMenuMsg and IContextMenu3::HandleMenuMsg2: the `late` submenu starts
/// its timer when it opens; the entry drawn here gets a size and a filled rectangle.
unsafe extern "system" fn menu_msg(_: This, msg: u32, wparam: usize, lparam: isize) -> Hresult {
    const WM_DRAWITEM: u32 = 0x2B;
    const WM_MEASUREITEM: u32 = 0x2C;
    const WM_INITMENUPOPUP: u32 = 0x117;
    const MF_BYPOSITION: u32 = 0x400;
    enter("HandleMenuMsg", &format!("msg={msg:#x} wparam={wparam:#x}"));
    // SAFETY: for these two messages lparam is the MEASUREITEMSTRUCT / DRAWITEMSTRUCT of the
    // menu's window procedure (x64 layout: width and height at 12 and 16; DC at 32, rectangle
    // at 40). The timer runs on this thread, which pumps messages while a menu is up.
    unsafe {
        match msg {
            WM_INITMENUPOPUP if wparam != 0 && wparam as isize == LATE_SUB.load(Ordering::Relaxed) => {
                if LATE_WAITS.swap(false, Ordering::Relaxed) {
                    DeleteMenu(wparam as isize, 0, MF_BYPOSITION);
                    SetTimer(0, 0, 100, late_entry);
                }
            }
            WM_MEASUREITEM => {
                *((lparam + 12) as *mut u32) = 120;
                *((lparam + 16) as *mut u32) = 24;
            }
            WM_DRAWITEM => {
                const COLOR_HIGHLIGHT: i32 = 13;
                let dc = *((lparam + 32) as *const isize);
                FillRect(dc, (lparam + 40) as *const [i32; 4], GetSysColorBrush(COLOR_HIGHLIGHT));
            }
            _ => {}
        }
    }
    S_OK
}

unsafe extern "system" fn menu_msg2(
    this: This,
    msg: u32,
    wparam: usize,
    lparam: isize,
    result: *mut isize,
) -> Hresult {
    // SAFETY: the result pointer is the host's, or null.
    unsafe {
        if !result.is_null() {
            *result = 0;
        }
        menu_msg(this, msg, wparam, lparam)
    }
}

/// The timer of the `late` submenu: one more entry at each tick until it has them all.
unsafe extern "system" fn late_entry(_: isize, _: u32, timer: usize, _: u32) {
    let sub = LATE_SUB.load(Ordering::Relaxed);
    // SAFETY: plain calls on the submenu made in QueryContextMenu; a handle of a menu that is
    // gone by now only fails them.
    unsafe {
        let have = GetMenuItemCount(sub);
        if have < 0 || have as u32 >= LATE_WANT.load(Ordering::Relaxed) {
            KillTimer(0, timer);
            return;
        }
        let id = LATE_FIRST.load(Ordering::Relaxed) + have as u32;
        let text = wide(&format!("PF popup entry {}", have + 1));
        AppendMenuW(sub, 0, id as usize, text.as_ptr());
        log("LateEntry", &format!("entry {} of the submenu", have + 1));
    }
}

unsafe extern "system" fn copy(
    _: This,
    _window: isize,
    func: u32,
    _flags: u32,
    _src: *const u16,
    _: u32,
    dest: *const u16,
    _: u32,
) -> u32 {
    enter("CopyCallback", &format!("func={func}"));
    const IDYES: u32 = 6;
    const IDNO: u32 = 7;
    let refuse = folder().join("refuse.txt");
    if !refuse.exists() || dest.is_null() {
        return IDYES;
    }
    // SAFETY: the shell passes a string that ends with a zero.
    let dest = unsafe {
        let len = (0..).take_while(|&i| *dest.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(dest, len))
    };
    let _ = std::fs::write(refuse, dest);
    IDNO
}

unsafe extern "system" fn command_factory_query(
    _: This,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    // SAFETY: COM hands valid pointers.
    unsafe {
        let known = *iid == IID_UNKNOWN || *iid == IID_CLASS_FACTORY;
        *out = if known {
            &COMMAND_FACTORY as *const _ as *mut c_void
        } else {
            std::ptr::null_mut()
        };
        if known { S_OK } else { E_NOINTERFACE }
    }
}

unsafe extern "system" fn command_create(
    _: This,
    _outer: This,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    // SAFETY: forwards COM's pointers.
    unsafe { command_query(std::ptr::null_mut(), iid, out) }
}

unsafe extern "system" fn command_query(
    _: This,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    // SAFETY: COM hands valid pointers.
    unsafe {
        let known = *iid == IID_UNKNOWN || *iid == IID_EXPLORER_COMMAND;
        *out = if known {
            &COMMAND as *const _ as *mut c_void
        } else {
            std::ptr::null_mut()
        };
        if known { S_OK } else { E_NOINTERFACE }
    }
}

unsafe extern "system" fn command_title(_: This, _items: This, out: *mut *mut u16) -> Hresult {
    let text: Vec<u16> = "PF command test"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: a block of the text's size from the allocator the caller frees it with.
    unsafe {
        let block = CoTaskMemAlloc(text.len() * 2) as *mut u16;
        if block.is_null() {
            *out = std::ptr::null_mut();
            return E_FAIL;
        }
        std::ptr::copy_nonoverlapping(text.as_ptr(), block, text.len());
        *out = block;
    }
    S_OK
}

unsafe extern "system" fn command_no_text(_: This, _items: This, out: *mut *mut u16) -> Hresult {
    // SAFETY: COM hands a valid pointer.
    unsafe { *out = std::ptr::null_mut() };
    E_NOTIMPL
}

unsafe extern "system" fn command_name(_: This, out: *mut Guid) -> Hresult {
    // SAFETY: COM hands a valid pointer.
    unsafe { *out = CLSID_COMMAND };
    S_OK
}

/// The command is there (ECS_ENABLED) when Windows gives leave to be slow (after 1.5 s with
/// `pending-slow`; hidden after 1.5 s with `pending-hidden`). Asked without it,
/// `command.txt` decides: `refuse-fast` fails, the `pending-` ones answer E_PENDING.
unsafe extern "system" fn command_state(
    _: This,
    _items: This,
    ok_to_be_slow: i32,
    out: *mut u32,
) -> Hresult {
    const ECS_HIDDEN: u32 = 2;
    let mode = std::fs::read_to_string(folder().join("command.txt")).unwrap_or_default();
    let mode = mode.trim();
    let slow = ok_to_be_slow != 0;
    let answer = match (slow, mode) {
        (false, "refuse-fast") => E_FAIL,
        (false, "pending-fast" | "pending-slow" | "pending-hidden") => E_PENDING,
        _ => S_OK,
    };
    if slow && (mode == "pending-slow" || mode == "pending-hidden") {
        std::thread::sleep(std::time::Duration::from_millis(1500));
    }
    let state = if slow && mode == "pending-hidden" {
        ECS_HIDDEN
    } else {
        0 // ECS_ENABLED
    };
    // SAFETY: COM hands a valid pointer.
    unsafe { *out = state };
    enter(
        "CommandState",
        &format!("okToBeSlow={slow} answer={answer:#x} state={state}"),
    );
    answer
}

unsafe extern "system" fn command_invoke(_: This, _items: This, _bind: This) -> Hresult {
    enter("CommandInvoke", "");
    S_OK
}

unsafe extern "system" fn command_flags(_: This, out: *mut u32) -> Hresult {
    // SAFETY: COM hands a valid pointer. 0 is ECF_DEFAULT.
    unsafe { *out = 0 };
    S_OK
}

unsafe extern "system" fn command_sub_commands(_: This, out: *mut *mut c_void) -> Hresult {
    // SAFETY: COM hands a valid pointer.
    unsafe { *out = std::ptr::null_mut() };
    E_NOTIMPL
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(module: isize, reason: u32, _: *mut c_void) -> i32 {
    const DLL_PROCESS_ATTACH: u32 = 1;
    if reason == DLL_PROCESS_ATTACH {
        // The copy loaded by `unload` (pf_shellext_spin.dll) records nothing.
        let mut name = [0u16; 520];
        // SAFETY: buffer of the stated length.
        let n = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), 520) };
        if String::from_utf16_lossy(&name[..n as usize]).ends_with("_spin.dll") {
            return 1;
        }
        MODULE.store(module, Ordering::Relaxed);
        enter("DllMain", "");
    }
    1
}

/// Runs for `us` microseconds, 48 calls deep in this DLL (the helper copy's function, see
/// `unload`): a thread stopped meanwhile has that many return addresses of this DLL on its
/// stack.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn pf_spin(us: u32) {
    nested(48, us);
}

#[inline(never)]
fn nested(depth: u32, us: u32) -> u32 {
    if depth == 0 {
        let end = std::time::Instant::now() + std::time::Duration::from_micros(us as u64);
        while std::time::Instant::now() < end {
            std::hint::spin_loop();
        }
        return 0;
    }
    // Called through a pointer the compiler cannot see through, with work after the call:
    // every level stays a call of its own.
    let next: fn(u32, u32) -> u32 = std::hint::black_box(nested);
    std::hint::black_box(next(depth - 1, us)) + 1
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    clsid: *const Guid,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    // SAFETY: COM hands valid pointers.
    unsafe {
        let command = Guid(CLSID_COMMAND.0, (*clsid).1, (*clsid).2, (*clsid).3);
        if *clsid != CLSID_FAULT && command == CLSID_COMMAND {
            log("DllGetClassObject", "the menu command");
            return command_factory_query(std::ptr::null_mut(), iid, out);
        }
        if *clsid != CLSID_FAULT {
            *out = std::ptr::null_mut();
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        enter("DllGetClassObject", "");
        factory_query(std::ptr::null_mut(), iid, out)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllCanUnloadNow() -> Hresult {
    S_FALSE
}
