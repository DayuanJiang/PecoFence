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

#![windows_subsystem = "windows"]
#![allow(non_snake_case)]

use std::ffi::c_void;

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

/// The hook that makes the system show the old dialog; it handles nothing itself.
unsafe extern "system" fn hook(_dlg: isize, _msg: u32, _wparam: usize, _lparam: isize) -> usize {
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
