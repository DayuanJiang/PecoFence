//! Common file dialogs (`IFileOpenDialog` / `IFileSaveDialog`) for config import / export and
//! picking a folder to show on the desktop. Each waits for the person and handles this thread's
//! messages meanwhile: `window::pumping` keeps that time out of a command's.

use crate::bindings::*;
use crate::wide::to_wide;
use std::path::PathBuf;
use windows_core::{Interface, PCWSTR, Result};

// ShObjIdl_core.h; not in the generated bindings.
const FOS_PICKFOLDERS: FILEOPENDIALOGOPTIONS = 0x20;

fn result_path(dialog: &IFileDialog) -> Result<PathBuf> {
    // SAFETY: COM calls on a live dialog after a successful Show.
    unsafe {
        let item = dialog.GetResult()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(p.0.cast());
        Ok(PathBuf::from(s))
    }
}

/// "Save as" for a JSON file. `None` when the user cancelled.
pub fn save_json(
    owner: Option<HWND>,
    title: &str,
    suggested_name: &str,
) -> Result<Option<PathBuf>> {
    let title_w = to_wide(title);
    let name_w = to_wide(suggested_name);
    let filter_name = to_wide(pecofence_core::i18n::text("JSON 文件 (*.json)"));
    let filter_spec = to_wide("*.json");
    let ext = to_wide("json");
    // SAFETY: COM object created here; all strings outlive the calls.
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL as u32)?;
        let base: IFileDialog = dialog.cast()?;
        base.SetOptions(FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_OVERWRITEPROMPT)
            .ok()?;
        let spec = COMDLG_FILTERSPEC {
            pszName: PCWSTR(filter_name.as_ptr()),
            pszSpec: PCWSTR(filter_spec.as_ptr()),
        };
        base.SetFileTypes(1, &spec).ok()?;
        base.SetDefaultExtension(PCWSTR(ext.as_ptr())).ok()?;
        base.SetTitle(PCWSTR(title_w.as_ptr())).ok()?;
        base.SetFileName(PCWSTR(name_w.as_ptr())).ok()?;
        let hr = showing(|| base.Show(owner));
        if hr.is_err() {
            // ERROR_CANCELLED and friends: not an error for the caller.
            return Ok(None);
        }
        result_path(&base).map(Some)
    }
}

/// "Open" for a JSON file. `None` when the user cancelled.
pub fn open_json(owner: Option<HWND>, title: &str) -> Result<Option<PathBuf>> {
    let title_w = to_wide(title);
    let filter_name = to_wide(pecofence_core::i18n::text("JSON 文件 (*.json)"));
    let filter_spec = to_wide("*.json");
    // SAFETY: COM object created here; all strings outlive the calls.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL as u32)?;
        let base: IFileDialog = dialog.cast()?;
        base.SetOptions(FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST)
            .ok()?;
        let spec = COMDLG_FILTERSPEC {
            pszName: PCWSTR(filter_name.as_ptr()),
            pszSpec: PCWSTR(filter_spec.as_ptr()),
        };
        base.SetFileTypes(1, &spec).ok()?;
        base.SetTitle(PCWSTR(title_w.as_ptr())).ok()?;
        let hr = showing(|| base.Show(owner));
        if hr.is_err() {
            return Ok(None);
        }
        result_path(&base).map(Some)
    }
}

/// "Open" for a file of the kinds `patterns` names (`*.m3u;*.pls`), which the dialog shows as its
/// only type. `None` when the user cancelled.
pub fn open_file_of(owner: Option<HWND>, title: &str, patterns: &str) -> Result<Option<PathBuf>> {
    let title_w = to_wide(title);
    let filter_name = to_wide(patterns);
    let filter_spec = to_wide(patterns);
    // SAFETY: COM object created here; all strings outlive the calls.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL as u32)?;
        let base: IFileDialog = dialog.cast()?;
        base.SetOptions(FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST)
            .ok()?;
        let spec = COMDLG_FILTERSPEC {
            pszName: PCWSTR(filter_name.as_ptr()),
            pszSpec: PCWSTR(filter_spec.as_ptr()),
        };
        base.SetFileTypes(1, &spec).ok()?;
        base.SetTitle(PCWSTR(title_w.as_ptr())).ok()?;
        if showing(|| base.Show(owner)).is_err() {
            return Ok(None);
        }
        result_path(&base).map(Some)
    }
}

/// "Open" for a script a script fence runs (脚本栅栏): PowerShell, Python, batch, JavaScript or a
/// program. `None` when the user cancelled.
pub fn open_script(owner: Option<HWND>, title: &str) -> Result<Option<PathBuf>> {
    let title_w = to_wide(title);
    let filter_name = to_wide(pecofence_core::i18n::text("脚本"));
    let filter_spec = to_wide("*.ps1;*.py;*.pyw;*.cmd;*.bat;*.js;*.exe");
    // SAFETY: COM object created here; all strings outlive the calls.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL as u32)?;
        let base: IFileDialog = dialog.cast()?;
        base.SetOptions(FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST)
            .ok()?;
        let spec = COMDLG_FILTERSPEC {
            pszName: PCWSTR(filter_name.as_ptr()),
            pszSpec: PCWSTR(filter_spec.as_ptr()),
        };
        base.SetFileTypes(1, &spec).ok()?;
        base.SetTitle(PCWSTR(title_w.as_ptr())).ok()?;
        let hr = showing(|| base.Show(owner));
        if hr.is_err() {
            return Ok(None);
        }
        result_path(&base).map(Some)
    }
}

/// "Open" for a launcher's item: a program (`.exe`, `.lnk`) or any file; a shortcut stays a
/// shortcut. `None` when the user cancelled.
pub fn pick_file(owner: Option<HWND>, title: &str, programs: bool) -> Result<Option<PathBuf>> {
    const FOS_NODEREFERENCELINKS: FILEOPENDIALOGOPTIONS = 0x10_0000;
    let title_w = to_wide(title);
    let filter_name = to_wide(pecofence_core::i18n::text("程序"));
    let filter_spec = to_wide("*.exe;*.lnk");
    // SAFETY: COM object created here; all strings outlive the calls.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL as u32)?;
        let base: IFileDialog = dialog.cast()?;
        let options = FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST;
        base.SetOptions(options | FOS_NODEREFERENCELINKS).ok()?;
        if programs {
            let spec = COMDLG_FILTERSPEC {
                pszName: PCWSTR(filter_name.as_ptr()),
                pszSpec: PCWSTR(filter_spec.as_ptr()),
            };
            base.SetFileTypes(1, &spec).ok()?;
        }
        base.SetTitle(PCWSTR(title_w.as_ptr())).ok()?;
        if showing(|| base.Show(owner)).is_err() {
            return Ok(None);
        }
        result_path(&base).map(Some)
    }
}

/// Shows one of Windows' own file or folder dialogs; the line says that it opens. The first
/// one of a run keeps the thread a few hundred milliseconds before it takes messages (Windows
/// reads the dialog's code from the disk), and the desktop tests' UI thread guard knows that
/// wait by this line (scripts/wintest/guard.ps1).
fn showing<T>(show: impl FnOnce() -> T) -> T {
    tracing::info!("file dialog: opens");
    crate::window::pumping(show)
}

/// [`pick_folder`] with the picker's top-left corner at (`x`, `y`) of the screen, moved in by
/// Windows where it would not fit on that monitor. Windows opens a common dialog at the top-left
/// corner of its owner and, without an owner, at the corner of the screen: the owner here is a
/// hidden window at that point (stress round marquee-13).
pub fn pick_folder_at(x: i32, y: i32, title: &str) -> Result<Option<PathBuf>> {
    let class = to_wide("STATIC");
    // SAFETY: a hidden window of a system class, destroyed below on the thread that made it.
    let owner = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW as u32,
            PCWSTR(class.as_ptr()),
            PCWSTR::null(),
            WS_POPUP,
            x,
            y,
            1,
            1,
            None,
            None,
            None,
            None,
        )
    };
    let picked = pick_folder((!owner.0.is_null()).then_some(owner), title);
    if !owner.0.is_null() {
        // SAFETY: the window made above.
        unsafe {
            let _ = DestroyWindow(owner);
        }
    }
    picked
}

/// Brings this process's open file dialog titled `title` to the front; false when there is
/// none on screen.
pub fn raise_dialog(title: &str) -> bool {
    // SAFETY: plain FFI call.
    let own = unsafe { GetCurrentProcessId() };
    for hwnd in crate::desktop::windows_of_class("#32770") {
        if crate::desktop::window_pid(hwnd) != own || !crate::desktop::is_visible(hwnd) {
            continue;
        }
        let mut buf = [0u16; 256];
        // SAFETY: the buffer outlives the call and its length is passed.
        let n = unsafe {
            GetWindowTextW(
                hwnd,
                windows_core::PWSTR(buf.as_mut_ptr()),
                buf.len() as i32,
            )
        };
        if String::from_utf16_lossy(&buf[..n.max(0) as usize]) == title {
            return crate::window::claim_foreground(hwnd);
        }
    }
    false
}

/// "Select folder" picker. `None` when the user cancelled.
pub fn pick_folder(owner: Option<HWND>, title: &str) -> Result<Option<PathBuf>> {
    let title_w = to_wide(title);
    // SAFETY: COM object created here; all strings outlive the calls.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL as u32)?;
        let base: IFileDialog = dialog.cast()?;
        base.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
            .ok()?;
        base.SetTitle(PCWSTR(title_w.as_ptr())).ok()?;
        let hr = showing(|| base.Show(owner));
        if hr.is_err() {
            return Ok(None);
        }
        result_path(&base).map(Some)
    }
}
