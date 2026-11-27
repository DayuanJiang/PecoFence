//! A program for tests only: shows the old Explorer-style Open or Save dialog, the one
//! `GetOpenFileNameW` / `GetSaveFileNameW` fall back to when the caller gives a hook
//! (`OFN_EXPLORER | OFN_ENABLEHOOK`): a file list (`SHELLDLL_DefView`) and a file name box
//! (`ComboBoxEx32` 1148), but no address bar. 3ds Max's Open File / Save As are such dialogs
//! (GitHub #263).
//!
//!   pf_old_dialog.exe open|save [--dir <folder>] [--name <text>] [--out <file>]
//!
//! The dialog's title is "Old Open" or "Old Save". When it closes, `--out` gets one line:
//! `ok <path>` (the file the dialog returned) or `cancelled`.
//!
//! Stand-ins for dialogs that do not behave (one per run):
//!   --refuse-path   the file name box does not take a text with a full path (a write that
//!                   never arrived)
//!   --slow-ok <ms>  the OK command waits that long, handling the messages sent to the dialog
//!                   meanwhile, before the dialog reads its file name box
//!   --own-box       the file name box has another control id than 1148 (a program's own
//!                   dialog around Explorer's file list)
//!   --no-ok         the OK button is hidden

#![windows_subsystem = "windows"]
#![allow(non_snake_case)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

type Hook = unsafe extern "system" fn(isize, u32, usize, isize) -> usize;

#[repr(C)]
struct OpenFileNameW {
    lStructSize: u32,
    hwndOwner: isize,
    hInstance: isize,
    lpstrFilter: *const u16,
    lpstrCustomFilter: *mut u16,
    nMaxCustFilter: u32,
    nFilterIndex: u32,
    lpstrFile: *mut u16,
    nMaxFile: u32,
    lpstrFileTitle: *mut u16,
    nMaxFileTitle: u32,
    lpstrInitialDir: *const u16,
    lpstrTitle: *const u16,
    Flags: u32,
    nFileOffset: u16,
    nFileExtension: u16,
    lpstrDefExt: *const u16,
    lCustData: isize,
    lpfnHook: Option<Hook>,
    lpTemplateName: *const u16,
    pvReserved: *mut c_void,
    dwReserved: u32,
    FlagsEx: u32,
}

const OFN_OVERWRITEPROMPT: u32 = 0x2;
const OFN_HIDEREADONLY: u32 = 0x4;
const OFN_ENABLEHOOK: u32 = 0x20;
const OFN_PATHMUSTEXIST: u32 = 0x800;
const OFN_FILEMUSTEXIST: u32 = 0x1000;
const OFN_EXPLORER: u32 = 0x8_0000;
const OFN_ENABLESIZING: u32 = 0x80_0000;

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
}

#[repr(C)]
struct Msg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: [i32; 2],
    private: u32,
}

type WndProc = unsafe extern "system" fn(isize, u32, usize, isize) -> isize;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetParent(hwnd: isize) -> isize;
    fn GetDlgItem(dlg: isize, id: i32) -> isize;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
    fn CallWindowProcW(proc: isize, hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn ShowWindow(hwnd: isize, show: i32) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32, remove: u32) -> i32;
}

const WM_SETTEXT: u32 = 0x000C;
const WM_INITDIALOG: u32 = 0x0110;
const WM_COMMAND: u32 = 0x0111;
const CBEM_GETEDITCONTROL: u32 = 0x0407;
const GWLP_WNDPROC: i32 = -4;
const GWLP_ID: i32 = -12;
/// The file name combo box of the old dialog, and its OK button.
const FILE_NAME: i32 = 1148;
const OK: i32 = 1;

/// The stand-in asked for (see the top of the file), and `--slow-ok`'s wait.
static REFUSE_PATH: AtomicU32 = AtomicU32::new(0);
static SLOW_OK_MS: AtomicU32 = AtomicU32::new(0);
static OWN_BOX: AtomicU32 = AtomicU32::new(0);
static NO_OK: AtomicU32 = AtomicU32::new(0);
/// The window procedures the stand-ins replaced.
static EDIT_PROC: AtomicIsize = AtomicIsize::new(0);
static DIALOG_PROC: AtomicIsize = AtomicIsize::new(0);

/// `--refuse-path`: a text with `:\` in it is dropped.
unsafe extern "system" fn edit_proc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize {
    if msg == WM_SETTEXT && lparam != 0 {
        // SAFETY: WM_SETTEXT carries a NUL-terminated string.
        let text = unsafe {
            let p = lparam as *const u16;
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        };
        if text.contains(":\\") {
            return 1;
        }
    }
    // SAFETY: the procedure this one replaced, with the message as it came.
    unsafe { CallWindowProcW(EDIT_PROC.load(Ordering::Relaxed), hwnd, msg, wparam, lparam) }
}

/// `--slow-ok`: the OK command waits, and messages sent to this thread are handled meanwhile.
unsafe extern "system" fn dialog_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_COMMAND && (wparam & 0xFFFF) as i32 == OK {
        let until = std::time::Instant::now()
            + std::time::Duration::from_millis(SLOW_OK_MS.load(Ordering::Relaxed) as u64);
        while std::time::Instant::now() < until {
            let mut m = std::mem::MaybeUninit::<Msg>::uninit();
            // SAFETY: looks at the queue without taking a message, which lets the system
            // deliver the messages other threads sent.
            unsafe { PeekMessageW(m.as_mut_ptr(), 0, 0, 0, 0) };
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    // SAFETY: the procedure this one replaced, with the message as it came.
    unsafe {
        CallWindowProcW(
            DIALOG_PROC.load(Ordering::Relaxed),
            hwnd,
            msg,
            wparam,
            lparam,
        )
    }
}

/// The hook that makes the system show the old dialog. It handles nothing itself; when the
/// dialog is built it puts the stand-in asked for in place.
unsafe extern "system" fn hook(child: isize, msg: u32, _wparam: usize, _lparam: isize) -> usize {
    if msg == WM_INITDIALOG {
        // SAFETY: plain FFI calls on this program's own dialog (the hook's window is a child
        // of it).
        unsafe {
            let dlg = GetParent(child);
            let combo = GetDlgItem(dlg, FILE_NAME);
            if REFUSE_PATH.load(Ordering::Relaxed) != 0 {
                let edit = SendMessageW(combo, CBEM_GETEDITCONTROL, 0, 0);
                let proc: WndProc = edit_proc;
                EDIT_PROC.store(
                    SetWindowLongPtrW(edit, GWLP_WNDPROC, proc as usize as isize),
                    Ordering::Relaxed,
                );
            }
            if SLOW_OK_MS.load(Ordering::Relaxed) != 0 {
                let proc: WndProc = dialog_proc;
                DIALOG_PROC.store(
                    SetWindowLongPtrW(dlg, GWLP_WNDPROC, proc as usize as isize),
                    Ordering::Relaxed,
                );
            }
            if OWN_BOX.load(Ordering::Relaxed) != 0 {
                SetWindowLongPtrW(combo, GWLP_ID, 9001);
            }
            if NO_OK.load(Ordering::Relaxed) != 0 {
                // Hidden, as the dialog itself enables a disabled OK button again.
                ShowWindow(GetDlgItem(dlg, OK), 0);
            }
        }
    }
    0
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let save = args.first().map(String::as_str) == Some("save");
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let has = |name: &str| args.iter().any(|a| a == name) as u32;
    REFUSE_PATH.store(has("--refuse-path"), Ordering::Relaxed);
    OWN_BOX.store(has("--own-box"), Ordering::Relaxed);
    NO_OK.store(has("--no-ok"), Ordering::Relaxed);
    let slow = value("--slow-ok").and_then(|ms| ms.parse().ok());
    SLOW_OK_MS.store(slow.unwrap_or(0), Ordering::Relaxed);
    let dir = value("--dir").map(|d| wide(&d));
    let mut file = vec![0u16; 1024];
    if let Some(name) = value("--name") {
        let name = wide(&name);
        file[..name.len()].copy_from_slice(&name);
    }
    let filter = wide("All files\0*.*\0Text files\0*.txt\0");
    let title = wide(if save { "Old Save" } else { "Old Open" });
    let ext = wide("txt");
    let mut ofn = OpenFileNameW {
        lStructSize: size_of::<OpenFileNameW>() as u32,
        hwndOwner: 0,
        hInstance: 0,
        lpstrFilter: filter.as_ptr(),
        lpstrCustomFilter: std::ptr::null_mut(),
        nMaxCustFilter: 0,
        nFilterIndex: 1,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrFileTitle: std::ptr::null_mut(),
        nMaxFileTitle: 0,
        lpstrInitialDir: dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_ENABLEHOOK
            | OFN_ENABLESIZING
            | OFN_HIDEREADONLY
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        nFileOffset: 0,
        nFileExtension: 0,
        lpstrDefExt: if save { ext.as_ptr() } else { std::ptr::null() },
        lCustData: 0,
        lpfnHook: Some(hook),
        lpTemplateName: std::ptr::null(),
        pvReserved: std::ptr::null_mut(),
        dwReserved: 0,
        FlagsEx: 0,
    };
    // SAFETY: the structure and every buffer it points to outlive the call.
    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        }
    } != 0;
    if let Some(out) = value("--out") {
        let len = file.iter().position(|&c| c == 0).unwrap_or(0);
        let line = if ok {
            format!("ok {}\n", String::from_utf16_lossy(&file[..len]))
        } else {
            "cancelled\n".to_string()
        };
        let _ = std::fs::write(out, line);
    }
}
