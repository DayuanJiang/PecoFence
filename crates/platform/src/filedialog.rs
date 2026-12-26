//! Common file dialogs (`IFileOpenDialog` / `IFileSaveDialog`) for config import / export and
//! picking a folder to show on the desktop.
//!
//! Windows' dialog holds a folder view of Explorer's kind inside the process that shows it,
//! and that view loads the icon overlay handlers (and, at a right-click in it, the menu
//! extensions) of other programs. So PecoFence does not show these dialogs itself: every
//! function here builds a [`Dialog`] and hands it to [`set_remote`]'s function, which has a
//! single-shot process of the shell helper show it ([`show`] there). Only when no such
//! process could be created is the dialog shown in this process, as it was before the helper.
//! Either way the caller waits for the person and this thread's messages are handled meanwhile.

use crate::bindings::*;
use crate::wide::to_wide;
pub use pecofence_ipc::shell::Dialog;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use windows_core::{Interface, PCWSTR, Result};

// ShObjIdl_core.h; not in the generated bindings.
const FOS_PICKFOLDERS: FILEOPENDIALOGOPTIONS = 0x20;
const FOS_NODEREFERENCELINKS: FILEOPENDIALOGOPTIONS = 0x10_0000;
/// Options of every "Open" for a file.
const OPEN_FILE: FILEOPENDIALOGOPTIONS =
    FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST;

/// Shows `dialog` for `owner` somewhere else than in this process. `None`: it could not (no
/// helper process could be created) and nothing was shown; `Some`: the person's answer.
pub type Remote = Box<dyn Fn(&Dialog, Option<HWND>) -> Option<Option<PathBuf>> + Send + Sync>;
static REMOTE: OnceLock<Remote> = OnceLock::new();

/// PecoFence's way to show a dialog in a process of the shell helper. Set once, at the start;
/// a process that never sets it (the helper itself, the tests) shows its dialogs itself.
pub fn set_remote(remote: Remote) {
    let _ = REMOTE.set(remote);
}

/// The dialog's answer: from the helper's process, or from this one when there is no helper.
fn ask(dialog: Dialog, owner: Option<HWND>) -> Result<Option<PathBuf>> {
    if let Some(answer) = REMOTE.get().and_then(|remote| remote(&dialog, owner)) {
        return Ok(answer);
    }
    let Some((x, y)) = dialog.at.filter(|_| owner.is_none()) else {
        return show(&dialog, owner, &|_| {});
    };
    // Windows opens a common dialog at the top-left corner of its owner and, without an
    // owner, at the corner of the screen: the owner here is a hidden window at that point
    // (stress round marquee-13).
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
    let picked = show(&dialog, (!owner.0.is_null()).then_some(owner), &|_| {});
    if !owner.0.is_null() {
        // SAFETY: the window made above.
        unsafe {
            let _ = DestroyWindow(owner);
        }
    }
    picked
}

/// Shows `dialog` in this process, owned by `owner`, and waits for the person. `None` when
/// the dialog was closed without a choice. The helper's process calls this; PecoFence itself
/// only when it has no helper. `stage` hears of the steps before the dialog shows (`made`,
/// `prepared`), for the log of a dialog that never came, and of `foreign`: the dialog is
/// another program's, in a window of that program.
pub fn show(
    dialog: &Dialog,
    owner: Option<HWND>,
    stage: &dyn Fn(&'static str),
) -> Result<Option<PathBuf>> {
    let wide = |text: &str| (!text.is_empty()).then(|| to_wide(text));
    let (title, name, extension) = (
        to_wide(&dialog.title),
        wide(&dialog.name),
        wide(&dialog.extension),
    );
    let filters: Vec<(Vec<u16>, Vec<u16>)> = (dialog.filters.iter())
        .map(|(label, patterns)| (to_wide(label), to_wide(patterns)))
        .collect();
    let specs: Vec<COMDLG_FILTERSPEC> = (filters.iter())
        .map(|(label, patterns)| COMDLG_FILTERSPEC {
            pszName: PCWSTR(label.as_ptr()),
            pszSpec: PCWSTR(patterns.as_ptr()),
        })
        .collect();
    // SAFETY: COM object created here; all strings outlive the calls.
    unsafe {
        let base: IFileDialog = if dialog.save {
            let save: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL as u32)?;
            save.cast()?
        } else {
            let open: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL as u32)?;
            open.cast()?
        };
        stage("made");
        // A file manager can stand in for Windows' dialog class (rustyfiles and Files register
        // themselves as the class's server for the user): its dialog is a window of its own
        // process, and no window of this one will say that the dialog is on screen.
        let (module, windows_own) = implementer(&base);
        tracing::info!(module, windows_own, "file dialog: made by");
        if !windows_own {
            stage("foreign");
        }
        base.SetOptions(dialog.options).ok()?;
        if !specs.is_empty() {
            base.SetFileTypes(specs.len() as u32, specs.as_ptr()).ok()?;
        }
        if let Some(extension) = &extension {
            base.SetDefaultExtension(PCWSTR(extension.as_ptr())).ok()?;
        }
        base.SetTitle(PCWSTR(title.as_ptr())).ok()?;
        if let Some(name) = &name {
            base.SetFileName(PCWSTR(name.as_ptr())).ok()?;
        }
        stage("prepared");
        tracing::info!("file dialog: opens");
        if crate::window::pumping(|| base.Show(owner)).is_err() {
            // ERROR_CANCELLED and friends: not an error for the caller.
            return Ok(None);
        }
        let item = base.GetResult()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(p.0.cast());
        Ok(Some(PathBuf::from(s)))
    }
}

/// The file name of the module whose code is behind `dialog` (`none`: code outside every
/// module, as a .NET object's is) and whether Windows ships it: comdlg32.dll today.
fn implementer(dialog: &IFileDialog) -> (String, bool) {
    // SAFETY: a COM interface pointer points at the address of its table of methods, whose
    // first entry is QueryInterface. (The table itself may be on the heap: rustyfiles' is.)
    let first = unsafe { **(windows_core::Interface::as_raw(dialog) as *const *const usize) };
    let Some(module) = crate::crashlog::module_holding(first as u64) else {
        return ("none".into(), false);
    };
    let path = crate::crashlog::module_path(Some(module));
    let windows_own = crate::crashlog::module_owner(&path) == "windows";
    let file = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
    (file, windows_own)
}

/// A dialog with `title` and `options` that offers one file type, or every file.
fn dialog(title: &str, options: FILEOPENDIALOGOPTIONS, filter: Option<(&str, &str)>) -> Dialog {
    Dialog {
        options,
        filters: filter
            .map(|(label, patterns)| (label.into(), patterns.into()))
            .into_iter()
            .collect(),
        title: title.into(),
        ..Dialog::default()
    }
}

/// "Save as" for a JSON file. `None` when the user cancelled.
pub fn save_json(
    owner: Option<HWND>,
    title: &str,
    suggested_name: &str,
) -> Result<Option<PathBuf>> {
    let options = FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_OVERWRITEPROMPT;
    let json = (pecofence_core::i18n::text("JSON 文件 (*.json)"), "*.json");
    let save = Dialog {
        save: true,
        extension: "json".into(),
        name: suggested_name.into(),
        ..dialog(title, options, Some(json))
    };
    ask(save, owner)
}

/// A single plugin export. The caller checks the actual name returned by Windows too.
pub fn save_file_of(
    owner: Option<HWND>,
    title: &str,
    name: &str,
    ext: &str,
) -> Result<Option<PathBuf>> {
    let filter = format!("*.{ext}");
    let options = FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_OVERWRITEPROMPT;
    ask(
        Dialog {
            save: true,
            extension: ext.into(),
            name: name.into(),
            ..dialog(title, options, Some((&filter, &filter)))
        },
        owner,
    )
}

/// "Open" for a JSON file. `None` when the user cancelled.
pub fn open_json(owner: Option<HWND>, title: &str) -> Result<Option<PathBuf>> {
    let json = (pecofence_core::i18n::text("JSON 文件 (*.json)"), "*.json");
    ask(dialog(title, OPEN_FILE, Some(json)), owner)
}

/// "Open" for a file of the kinds `patterns` names (`*.m3u;*.pls`), which the dialog shows as its
/// only type. `None` when the user cancelled.
pub fn open_file_of(owner: Option<HWND>, title: &str, patterns: &str) -> Result<Option<PathBuf>> {
    ask(dialog(title, OPEN_FILE, Some((patterns, patterns))), owner)
}

/// "Open" for a script a script fence runs (脚本栅栏): PowerShell, Python, batch, JavaScript or a
/// program. `None` when the user cancelled.
pub fn open_script(owner: Option<HWND>, title: &str) -> Result<Option<PathBuf>> {
    let scripts = (
        pecofence_core::i18n::text("脚本"),
        "*.ps1;*.py;*.pyw;*.cmd;*.bat;*.js;*.exe",
    );
    ask(dialog(title, OPEN_FILE, Some(scripts)), owner)
}

/// "Open" for a launcher's item: a program (`.exe`, `.lnk`) or any file; a shortcut stays a
/// shortcut. `None` when the user cancelled.
pub fn pick_file(owner: Option<HWND>, title: &str, programs: bool) -> Result<Option<PathBuf>> {
    let filter = programs.then(|| (pecofence_core::i18n::text("程序"), "*.exe;*.lnk"));
    ask(
        dialog(title, OPEN_FILE | FOS_NODEREFERENCELINKS, filter),
        owner,
    )
}

/// [`pick_folder`] with the picker's top-left corner at (`x`, `y`) of the screen, moved in by
/// Windows where it would not fit on that monitor.
pub fn pick_folder_at(x: i32, y: i32, title: &str) -> Result<Option<PathBuf>> {
    let at = Dialog {
        at: Some((x, y)),
        ..dialog(
            title,
            FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
            None,
        )
    };
    ask(at, None)
}

/// "Select folder" picker. `None` when the user cancelled.
pub fn pick_folder(owner: Option<HWND>, title: &str) -> Result<Option<PathBuf>> {
    let options = FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST;
    ask(dialog(title, options, None), owner)
}

/// The helper processes that show a dialog for PecoFence now ([`Behind::helper`],
/// [`note_helper`]): [`raise_dialog`] looks in them.
static HELPERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// A helper process shows a dialog for PecoFence (`shows`), or its dialog is over.
pub fn note_helper(pid: u32, shows: bool) {
    let mut helpers = HELPERS.lock().unwrap_or_else(|e| e.into_inner());
    helpers.retain(|p| *p != pid);
    if shows {
        helpers.push(pid);
    }
}

/// Whether process `pid` is a helper that shows a dialog for PecoFence now.
pub fn is_helper(pid: u32) -> bool {
    (HELPERS.lock().unwrap_or_else(|e| e.into_inner())).contains(&pid)
}

/// The dialogs on screen of this process and of the helper processes that show one for it.
fn dialogs_on_screen(pids: &[u32]) -> Vec<HWND> {
    let on_screen = |hwnd: &HWND| {
        pids.contains(&crate::desktop::window_pid(*hwnd)) && crate::desktop::is_visible(*hwnd)
    };
    (crate::desktop::windows_of_class("#32770").into_iter())
        .filter(on_screen)
        .collect()
}

/// Whether a dialog of this process is on screen: the helper says `shown` then.
pub fn on_screen() -> bool {
    // SAFETY: plain FFI call.
    !dialogs_on_screen(&[unsafe { GetCurrentProcessId() }]).is_empty()
}

/// The helper process `pid` says that its dialog is on screen. Windows lets that process come
/// to the front by itself only until PecoFence takes another click or key (a double-click on
/// the button that asked is enough), and the dialog then came up behind with nothing in front.
/// So PecoFence brings it to the front, unless another program is in front by now: a dialog
/// that opened inside PecoFence did not take the front from another program either. What was
/// done, for the log.
pub fn bring_forward(pid: u32) -> &'static str {
    let Some(dialog) = dialogs_on_screen(&[pid]).first().copied() else {
        return "no dialog on screen";
    };
    // SAFETY: plain FFI calls.
    let (front, own) = unsafe { (GetForegroundWindow(), GetCurrentProcessId()) };
    let of = crate::desktop::window_pid(front);
    match (front == dialog, front.0.is_null() || of == own || of == pid) {
        (true, _) => "in front by itself",
        (false, true) if crate::window::claim_foreground(dialog) => "brought to the front",
        (false, true) => "not let to the front",
        (false, false) => "another program is in front",
    }
}

/// Brings the open file dialog titled `title`, of this process or of a helper process that
/// shows one for it, to the front; false when there is none on screen.
pub fn raise_dialog(title: &str) -> bool {
    // SAFETY: plain FFI call.
    let mut pids = vec![unsafe { GetCurrentProcessId() }];
    pids.extend(HELPERS.lock().unwrap_or_else(|e| e.into_inner()).iter());
    for hwnd in dialogs_on_screen(&pids) {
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

/// A window of PecoFence while a helper process shows a dialog for it. Windows switches the
/// owner of a dialog off for as long as the dialog stands and brings the dialog forward when
/// the owner is clicked; this dialog's owner is a hidden window of the helper (an owner in
/// another process would tie the two programs' input together: a helper that hangs would
/// freeze the window), so PecoFence does both itself. Made and dropped on the window's thread.
pub struct Behind(HWND);

impl Behind {
    /// Switches `window` off, at the ask: a second click on what opened the dialog does nothing.
    pub fn new(window: HWND) -> Self {
        // SAFETY: plain FFI calls on a window of this thread.
        unsafe {
            let _ = EnableWindow(window, false.into());
            let _ = SetWindowSubclass(window, Some(behind_proc), BEHIND_ID, 0);
        }
        Self(window)
    }

    /// The helper process `pid` runs: a click on the window brings its dialog forward.
    pub fn helper(&self, pid: u32) {
        // SAFETY: as above; the same id replaces the data of the subclass.
        unsafe {
            let _ = SetWindowSubclass(self.0, Some(behind_proc), BEHIND_ID, pid as usize);
        }
    }

    /// The dialog is over: the window works again and, with `front`, takes the foreground
    /// the dialog had. True when it has it then.
    pub fn done(self, front: bool) -> bool {
        let window = self.0;
        drop(self);
        front && crate::window::claim_foreground(window)
    }
}

impl Drop for Behind {
    fn drop(&mut self) {
        // SAFETY: plain FFI calls; harmless on a window that is gone.
        unsafe {
            let _ = RemoveWindowSubclass(self.0, Some(behind_proc), BEHIND_ID);
            let _ = EnableWindow(self.0, true.into());
        }
    }
}

const BEHIND_ID: usize = 0x5046_4442; // "PFDB"

windows_core::link!("user32.dll" "system" fn EnableWindow(hwnd: HWND, enable: windows_core::BOOL) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn FlashWindowEx(info: *const FlashInfo) -> windows_core::BOOL);

/// `FLASHWINFO`.
#[repr(C)]
struct FlashInfo {
    size: u32,
    hwnd: HWND,
    flags: u32,
    count: u32,
    timeout: u32,
}

/// [`Behind`]: a press on the switched-off window (Windows tells it by the cursor message
/// with the hit "error"), or its activation from the taskbar, brings the helper's dialog to
/// the front; a press while the dialog is in front flashes the dialog's title, as Windows
/// does for a dialog and its owner. The window's own procedure gets every message as before.
unsafe extern "system" fn behind_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    pid: usize,
) -> LRESULT {
    const HTERROR: u16 = -2i16 as u16;
    let (hit, by) = (lparam.0 as u16, (lparam.0 >> 16) as u16 as i32);
    let pressed = msg == WM_SETCURSOR as u32
        && hit == HTERROR
        && [WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN].contains(&by);
    let activated = msg == WM_ACTIVATE as u32 && wparam.0 as u16 != 0;
    if (pressed || activated) && pid != 0 {
        if let Some(dialog) = dialogs_on_screen(&[pid as u32]).first().copied() {
            // SAFETY: plain FFI calls on another process's window.
            unsafe {
                if GetForegroundWindow() != dialog {
                    let raised = crate::window::claim_foreground(dialog);
                    tracing::info!(
                        raised,
                        pressed,
                        "file dialog: the window behind it was chosen, the dialog comes to the front"
                    );
                } else if pressed {
                    const FLASHW_CAPTION: u32 = 1;
                    let flash = FlashInfo {
                        size: size_of::<FlashInfo>() as u32,
                        hwnd: dialog,
                        flags: FLASHW_CAPTION,
                        count: 5,
                        timeout: 70,
                    };
                    let _ = FlashWindowEx(&flash);
                }
            }
        }
    }
    if msg == WM_NCDESTROY as u32 {
        // SAFETY: the subclass goes with its window.
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(behind_proc), BEHIND_ID);
        }
    }
    // SAFETY: forwarding the message being handled.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
