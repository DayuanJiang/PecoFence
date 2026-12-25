//! Open / Save dialogs of other programs and Explorer's folders, worked from outside their
//! processes (对话框跳转). Nothing is loaded into the other program: the dialog's own address
//! bar takes the path (its file name box in an old-style dialog, which has no address bar),
//! and Explorer reports its folder through the documented ShellWindows object.

use crate::bindings::*;
use crate::desktop::{class_name, is_visible};
use crate::wide::to_wide;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows_core::{Interface, PCWSTR};

/// How a jump ended, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JumpOutcome {
    /// The address bar shows the new folder (an old-style dialog: it took the folder typed into
    /// its file name box).
    Done,
    /// The keys were sent but the address bar did not change in time (a slow network folder,
    /// or the dialog refused the path). An old-style dialog: it did not answer before anything
    /// was typed, or its file name box still held the folder after the OK command (it shows
    /// that folder already, or it is slow).
    Unconfirmed,
    /// No address bar in this dialog, and no file name box to type the folder into.
    NoAddressBar,
    /// An old-style dialog: the folder was gone when its path was about to be typed (it was
    /// there when the jump began): nothing was sent.
    FolderGone,
    /// An old-style dialog: the file name box did not hold the folder after it was written
    /// there, so the OK command, which would act on what the box held, was not sent.
    BoxNotSet,
    /// An old-style dialog did not finish its OK command in time. It may still read its file
    /// name box, so the folder stays there and nothing is put back.
    OkPending,
    /// The address bar did not turn into a text box after the click.
    NoAddressEdit,
    /// The dialog already shows the folder: nothing was sent.
    AlreadyThere,
    /// The folder's path holds `%NAME%` of an environment variable, which the address bar
    /// would expand (`%OS%` becomes `Windows_NT`) and then fail to find: nothing was sent.
    VariableInPath,
}

/// True when the address text (`Address: C:\Users\me\Documents`) shows `dir`.
fn shows_folder(address: &str, dir: &Path) -> bool {
    let dir = dir.to_string_lossy().trim_end_matches('\\').to_lowercase();
    let address = address.trim_end_matches('\\').to_lowercase();
    if dir.is_empty() || !address.ends_with(&dir) {
        return false;
    }
    let head = &address[..address.len() - dir.len()];
    head.is_empty() || head.ends_with([' ', ':', '\u{FF1A}'])
}

/// True when the dialog's address bar shows `dir`. An old-style dialog: when its "Look in"
/// list shows `dir`'s own name (it has no path; another folder of that name looks the same).
pub fn dialog_shows(dlg: HWND, dir: &Path) -> bool {
    let Some(shown) = dialog_address(dlg) else {
        return false;
    };
    if child_of_class(dlg, "Address Band Root").is_some() {
        shows_folder(&shown, dir)
    } else {
        dir.file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(&shown))
    }
}

/// True when part of `path` between two `%` signs names an environment variable.
fn expands_variables(path: &str) -> bool {
    let parts: Vec<&str> = path.split('%').collect();
    parts.len() > 2
        && parts[1..parts.len() - 1]
            .iter()
            .any(|name| !name.is_empty() && std::env::var_os(name).is_some())
}

/// All descendants of `parent` (EnumChildWindows walks the whole tree).
fn descendants(parent: HWND) -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> windows_core::BOOL {
        // SAFETY: lparam is the Vec passed below, alive for the whole enumeration.
        let list = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        list.push(hwnd);
        windows_core::BOOL(1)
    }
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `list`, which outlives the call.
    unsafe {
        let _ = EnumChildWindows(
            Some(parent),
            Some(collect),
            LPARAM(&mut list as *mut Vec<HWND> as isize),
        );
    }
    list
}

fn child_of_class(parent: HWND, class: &str) -> Option<HWND> {
    descendants(parent)
        .into_iter()
        .find(|&h| class_name(h) == class)
}

fn window_text(hwnd: HWND) -> String {
    let mut buf = vec![0u16; 1024];
    let mut copied = 0usize;
    // SAFETY: WM_GETTEXT with a buffer of the given length; the system marshals it across
    // processes. A hung window times out.
    unsafe {
        let _ = SendMessageTimeoutW(
            hwnd,
            WM_GETTEXT as u32,
            WPARAM(buf.len()),
            LPARAM(buf.as_mut_ptr() as isize),
            SMTO_ABORTIFHUNG as u32,
            500,
            Some(&mut copied),
        );
    }
    String::from_utf16_lossy(&buf[..copied.min(buf.len())])
}

/// The breadcrumb toolbar of a dialog's address bar ("Address: C:\Users").
fn breadcrumbs(band: HWND) -> Option<HWND> {
    let parent = child_of_class(band, "Breadcrumb Parent")?;
    child_of_class(parent, "ToolbarWindow32")
}

/// A file dialog (Open, Save As, Select Folder): a `#32770` window with Explorer's file list
/// and either an Explorer address bar (the common dialog) or, in an old-style dialog, the
/// standard file name box and OK button ([`old_name_box`]). Message boxes, property sheets and
/// the Run dialog have no file list; a program's own dialog around a file list is taken only
/// when its file name box is known (Autodesk's Select File, [`old_name_box`]), as nothing
/// else says which of its boxes takes a folder.
pub fn is_file_dialog(hwnd: HWND) -> bool {
    !hwnd.0.is_null()
        && class_name(hwnd) == "#32770"
        && child_of_class(hwnd, "SHELLDLL_DefView").is_some()
        && (child_of_class(hwnd, "Address Band Root").is_some() || old_name_box(hwnd).is_some())
}

/// The file name box of a dialog without an address bar: the one of the old Explorer-style
/// dialog (`GetOpenFileName` with a hook or a template, as 3ds Max's Open File and Save As,
/// #263), combo box 1148, or edit 1152 in a program's older template; or the one of
/// Autodesk's own dialog ([`autodesk_name_box`]). Only beside an OK button (control 1) that
/// is enabled and on screen, as a jump presses it. In any other dialog a jump could type a
/// path into a box meant for something else and confirm it.
fn old_name_box(dlg: HWND) -> Option<HWND> {
    // SAFETY: plain FFI calls on another process's windows (read-only).
    unsafe {
        let ok = GetDlgItem(Some(dlg), 1);
        if ok.0.is_null()
            || class_name(ok) != "Button"
            || !IsWindowEnabled(ok).as_bool()
            || !is_visible(ok)
        {
            return None;
        }
        for id in [1148, 1152] {
            let c = GetDlgItem(Some(dlg), id);
            if !c.0.is_null() {
                return if class_name(c) == "Edit" {
                    Some(c)
                } else {
                    child_of_class(c, "Edit")
                };
            }
        }
        autodesk_name_box(dlg)
    }
}

/// "File name" and "Look in" of the file dialog that AutoCAD, AutoCAD LT and DWG TrueView draw
/// themselves ("Select File", #263): combo boxes with control ids of Autodesk's own.
const AUTODESK_FILE_NAME: i32 = 13006;
const AUTODESK_LOOK_IN: i32 = 13001;

/// The file name box of Autodesk's own file dialog in its OPEN kind: the edit of its "File
/// name" combo box, taken only beside its "Look in" list, so that another program's control
/// 13006 is not, and only when the OK button says "Open" ([`says_open`]).
/// Measured on DWG TrueView 2022. Open kind ("Select File"): a folder in that box and the OK
/// command send the dialog to the folder, with or without the separator at the path's end,
/// and the dialog stays open; unlike Windows' old dialog it leaves the path in the box
/// ([`keeps_typed_folder`]). SAVE kind ("Browse for Plot File", the same controls, OK reads
/// "Save"): the same folder and OK close the dialog and WRITE the file. So the save kind,
/// AutoCAD's Save Drawing As among it, is never typed into: it is no file dialog here.
fn autodesk_name_box(dlg: HWND) -> Option<HWND> {
    // SAFETY: plain FFI calls on another process's windows (read-only).
    unsafe {
        let name = GetDlgItem(Some(dlg), AUTODESK_FILE_NAME);
        let look_in = GetDlgItem(Some(dlg), AUTODESK_LOOK_IN);
        if name.0.is_null() || look_in.0.is_null() {
            return None;
        }
        if !says_open(&window_text(GetDlgItem(Some(dlg), 1))) {
            return None;
        }
        child_of_class(name, "Edit")
    }
}

/// Whether a button's label says "Open" in one of the languages AutoCAD comes in, whatever
/// its access key ("&Open", "打开(&O)"). Any other word, "Save" in any language and a word
/// not listed here alike, is a no: a dialog that is not known to open is left alone.
fn says_open(label: &str) -> bool {
    const OPEN: [&str; 13] = [
        "open",
        "打开",
        "開啟",
        "開く",
        "열기",
        "öffnen",
        "ouvrir",
        "abrir",
        "apri",
        "открыть",
        "otevřít",
        "otwórz",
        "megnyitás",
    ];
    let plain: String = label.chars().filter(|c| *c != '&').collect();
    let word = plain.split('(').next().unwrap_or("").trim().to_lowercase();
    OPEN.contains(&word.as_str())
}

/// Whether `edit` is a file name box whose dialog leaves a typed folder in it after it went
/// there (Autodesk's): the jump then reads the "Look in" list to know that the dialog went.
fn keeps_typed_folder(dlg: HWND, edit: HWND) -> bool {
    autodesk_name_box(dlg) == Some(edit)
}

/// The visible controls of a window that holds Explorer's file list, as `class#id` in window
/// order (at most 40): what the log says about a `#32770` window that was not taken for a
/// file dialog. `None` without a file list (a message box, a property sheet).
pub fn file_list_controls(hwnd: HWND) -> Option<String> {
    let all = descendants(hwnd);
    if !all.iter().any(|&h| class_name(h) == "SHELLDLL_DefView") {
        return None;
    }
    let names: Vec<String> = all
        .into_iter()
        .filter(|&h| is_visible(h))
        .take(40)
        // SAFETY: plain FFI call.
        .map(|h| format!("{}#{}", class_name(h), unsafe { GetDlgCtrlID(h) }))
        .collect();
    Some(names.join(" "))
}

/// An Explorer folder window.
pub fn is_explorer(hwnd: HWND) -> bool {
    !hwnd.0.is_null() && matches!(class_name(hwnd).as_str(), "CabinetWClass" | "ExploreWClass")
}

/// The topmost Explorer folder window, if any is open.
pub fn topmost_explorer() -> Option<HWND> {
    let class = to_wide("CabinetWClass");
    // SAFETY: plain FFI call with a NUL-terminated class name.
    let h = unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) };
    (!h.0.is_null() && is_visible(h)).then_some(h)
}

/// What the dialog's address bar shows ("Address: C:\Users\me\Documents"), for the log. An
/// old-style dialog: the folder's name in its "Look in" list (combo box 1137, or Autodesk's
/// own), if it has one.
pub fn dialog_address(dlg: HWND) -> Option<String> {
    match child_of_class(dlg, "Address Band Root") {
        Some(band) => breadcrumbs(band).map(window_text),
        None => {
            // SAFETY: plain FFI call on another process's window (read-only).
            let look_in = [1137, AUTODESK_LOOK_IN]
                .into_iter()
                .map(|id| unsafe { GetDlgItem(Some(dlg), id) })
                .find(|h| !h.0.is_null());
            look_in.map(window_text)
        }
    }
}

/// Waits (up to `max`) until no mouse button is held: a click on the dialog's title bar that
/// brought it to the front runs the window's move loop until the button comes up, and a click
/// posted to the address bar meanwhile is lost.
fn wait_buttons_up(max: Duration) {
    let start = Instant::now();
    // SAFETY: plain FFI calls reading the global button state.
    let held = || unsafe {
        [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
            .iter()
            .any(|&b| GetAsyncKeyState(b) < 0)
    };
    while held() && start.elapsed() < max {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The control of `dlg`'s thread that has the keyboard focus.
fn focused_control(dlg: HWND) -> Option<HWND> {
    // SAFETY: plain FFI calls with a sized out-structure.
    unsafe {
        let thread = GetWindowThreadProcessId(dlg, None);
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        (GetGUIThreadInfo(thread, &mut info).as_bool() && !info.hwndFocus.0.is_null())
            .then_some(info.hwndFocus)
    }
}

/// The selection of an edit control (EM_GETSEL with no pointers answers in its result).
fn edit_selection(edit: HWND) -> Option<(usize, usize)> {
    if class_name(edit) != "Edit" {
        return None;
    }
    let mut packed = 0usize;
    // SAFETY: a plain message whose answer is the packed selection; times out when hung.
    unsafe {
        let _ = SendMessageTimeoutW(
            edit,
            EM_GETSEL as u32,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG as u32,
            500,
            Some(&mut packed),
        );
    }
    Some((packed & 0xFFFF, (packed >> 16) & 0xFFFF))
}

/// Gives the keyboard focus back to `control` (in `dlg`'s thread): after Enter the address bar
/// keeps it, and the user expects the file name box (or the list) they were in.
fn restore_focus(dlg: HWND, control: HWND) {
    // SAFETY: the input states are joined only for the SetFocus call and detached right after.
    unsafe {
        let theirs = GetWindowThreadProcessId(dlg, None);
        let ours = GetCurrentThreadId();
        if theirs == 0 || !AttachThreadInput(ours, theirs, true).as_bool() {
            return;
        }
        let _ = SetFocus(Some(control));
        let _ = AttachThreadInput(ours, theirs, false);
    }
}

/// After a jump: the keyboard focus goes back to the control that had it (if it still
/// exists), and an edit control gets its selection back.
fn put_back_focus(dlg: HWND, focus: Option<HWND>, selection: Option<(usize, usize)>) {
    let Some(f) = focus.filter(|&f| crate::desktop::is_window(f)) else {
        return;
    };
    restore_focus(dlg, f);
    if let Some((start, end)) = selection {
        // SAFETY: a plain message with numbers only.
        unsafe {
            let _ = SendMessageTimeoutW(
                f,
                EM_SETSEL as u32,
                WPARAM(start),
                LPARAM(end as isize),
                SMTO_ABORTIFHUNG as u32,
                500,
                None,
            );
        }
    }
}

fn click_address_bar(crumbs: HWND, band: HWND) -> Option<HWND> {
    let mut rect = RECT::default();
    // SAFETY: out-pointer to a local.
    unsafe {
        let _ = GetClientRect(crumbs, &mut rect);
    }
    // GetClientRect answers in the dialog's own pixels, the ones its mouse messages use (also
    // for a program that is not DPI aware on a scaled screen: tested at 150 %).
    let x = (rect.right - 4).max(0);
    let y = rect.bottom / 2;
    let xy = LPARAM(((y as isize) << 16) | (x as isize & 0xFFFF));
    // SAFETY: plain FFI call.
    let dpi = unsafe { GetDpiForWindow(crumbs) };
    tracing::info!(dpi, x, y, "dialog: click on the address bar");
    // SAFETY: posting mouse messages to another process's window; no pointers involved.
    unsafe {
        let _ = PostMessageW(
            Some(crumbs),
            WM_LBUTTONDOWN as u32,
            WPARAM(MK_LBUTTON as usize),
            xy,
        );
        let _ = PostMessageW(Some(crumbs), WM_LBUTTONUP as u32, WPARAM(0), xy);
    }
    // The text box is created (or shown) once the dialog has handled the click.
    let start = Instant::now();
    loop {
        if let Some(e) = descendants(band)
            .into_iter()
            .find(|&h| class_name(h) == "Edit" && is_visible(h))
        {
            return Some(e);
        }
        if start.elapsed() > Duration::from_millis(800) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Sends dialog `dlg` to `dir`: clicks the empty end of its breadcrumb bar (posted, the real
/// mouse does not move) so the address text box appears, puts the path in and presses Enter
/// there. The typed file name of a Save dialog stays, and a Select Folder dialog stays open
/// (Enter in its folder box would choose the folder). An old-style dialog (no address bar)
/// takes the folder in its file name box ([`jump_by_name_box`]). Blocks up to about two
/// seconds: call it on a worker thread.
pub fn jump(dlg: HWND, dir: &Path) -> JumpOutcome {
    let Some(band) = child_of_class(dlg, "Address Band Root") else {
        return jump_by_name_box(dlg, dir);
    };
    let Some(crumbs) = breadcrumbs(band) else {
        return JumpOutcome::NoAddressBar;
    };
    let before = window_text(crumbs);
    // The address text would not change to confirm a jump to where the dialog already is.
    if shows_folder(&before, dir) {
        return JumpOutcome::AlreadyThere;
    }
    if expands_variables(&dir.to_string_lossy()) {
        return JumpOutcome::VariableInPath;
    }
    wait_buttons_up(Duration::from_secs(3));
    let focus = focused_control(dlg).filter(|&f| !descendants(band).contains(&f));
    // Focusing an edit selects all of it: the caret goes back where it was afterwards, so
    // typing does not replace a Save dialog's file name.
    let selection = focus.and_then(edit_selection);
    // A second click when the first came while the dialog was still busy (activating).
    let Some(edit) = click_address_bar(crumbs, band).or_else(|| click_address_bar(crumbs, band))
    else {
        return JumpOutcome::NoAddressEdit;
    };
    let text = to_wide(&dir.to_string_lossy());
    // SAFETY: WM_SETTEXT with a NUL-terminated buffer that outlives the call; the system
    // copies it into the other process. Enter is posted as plain key messages.
    unsafe {
        let _ = SendMessageTimeoutW(
            edit,
            WM_SETTEXT as u32,
            WPARAM(0),
            LPARAM(text.as_ptr() as isize),
            SMTO_ABORTIFHUNG as u32,
            1000,
            None,
        );
        let _ = PostMessageW(
            Some(edit),
            WM_KEYDOWN as u32,
            WPARAM(VK_RETURN as usize),
            LPARAM(0x001C_0001),
        );
        let _ = PostMessageW(
            Some(edit),
            WM_KEYUP as u32,
            WPARAM(VK_RETURN as usize),
            LPARAM(0xC01C_0001u32 as i32 as isize),
        );
    }
    let start = Instant::now();
    let mut outcome = JumpOutcome::Unconfirmed;
    while start.elapsed() < Duration::from_millis(1500) {
        std::thread::sleep(Duration::from_millis(50));
        let now = window_text(crumbs);
        if !now.is_empty() && now != before {
            outcome = JumpOutcome::Done;
            break;
        }
    }
    put_back_focus(dlg, focus, selection);
    // Unconfirmed: the folder may have been the one already shown.
    outcome
}

/// True when `hwnd`'s thread handles a message within half a second.
fn answers(hwnd: HWND) -> bool {
    // SAFETY: WM_NULL (0) carries nothing and does nothing.
    unsafe {
        SendMessageTimeoutW(
            hwnd,
            0,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG as u32,
            500,
            None,
        )
        .0 != 0
    }
}

/// Sends an old-style dialog (no address bar) to `dir` the way a user does there: the folder
/// goes into the file name box and the dialog's OK command opens it (OK on a folder never
/// opens or saves a file). The text the box held, the selection and the keyboard focus are put
/// back afterwards. Such a dialog does not tell which folder it shows, so a jump to the
/// folder it is in already is sent too (the dialog then does nothing). Blocks like [`jump`].
fn jump_by_name_box(dlg: HWND, dir: &Path) -> JumpOutcome {
    let Some(edit) = old_name_box(dlg) else {
        return JumpOutcome::NoAddressBar;
    };
    // With the separator at its end the path can only mean a folder: a path without one, of
    // a folder that is gone, would be a file name to save under.
    let mut path = dir.to_string_lossy().into_owned();
    if !path.ends_with('\\') {
        path.push('\\');
    }
    // The file name box expands `%NAME%` as the address bar does.
    if expands_variables(&path) {
        return JumpOutcome::VariableInPath;
    }
    wait_buttons_up(Duration::from_secs(3));
    // The text the user typed is read first: a dialog that does not answer keeps it.
    if !answers(dlg) {
        tracing::info!("dialog: an old-style dialog does not answer; nothing typed into it");
        return JumpOutcome::Unconfirmed;
    }
    // A second jump meanwhile would read this one's folder as the text the user typed.
    if TYPING.swap(true, Ordering::SeqCst) {
        tracing::info!("dialog: another jump is typing into a file name box; this one is dropped");
        return JumpOutcome::Unconfirmed;
    }
    let outcome = type_folder(dlg, edit, &path, dir);
    TYPING.store(false, Ordering::SeqCst);
    outcome
}

/// A jump is typing a folder into a file name box ([`jump_by_name_box`]).
static TYPING: AtomicBool = AtomicBool::new(false);

/// The typing of [`jump_by_name_box`]: `path` (`dir` as text) goes through `edit`, the file
/// name box of `dlg`.
fn type_folder(dlg: HWND, edit: HWND, path: &str, dir: &Path) -> JumpOutcome {
    let focus = focused_control(dlg);
    let selection = focus.and_then(edit_selection);
    let typed = window_text(edit);
    // In the folder it shows already the dialog does nothing with the path: likely when its
    // "Look in" list shows the folder's own name.
    let maybe_there = dialog_shows(dlg, dir);
    // The waits above took up to three seconds: the folder may be gone by now.
    if !dir.is_dir() {
        tracing::info!("dialog: the folder is gone; nothing typed into the old-style dialog");
        return JumpOutcome::FolderGone;
    }
    set_text(edit, path);
    // The OK command acts on what the box holds: it is sent only when that is the folder (a
    // write that timed out would leave the file name the user typed, to be opened or saved).
    if !window_text(edit).eq_ignore_ascii_case(path) {
        tracing::info!(
            "dialog: the file name box of an old-style dialog did not take the folder; OK not sent"
        );
        return JumpOutcome::BoxNotSet;
    }
    // Sent, not posted: the dialog reads the box inside this command, so the folder is read
    // before the typed text is back (a posted OK could find the user's file name there and
    // open or save that file).
    // SAFETY: a plain command with numbers only: the OK button (IDOK).
    let took = unsafe {
        SendMessageTimeoutW(
            dlg,
            WM_COMMAND as u32,
            WPARAM(1),
            LPARAM(0),
            SMTO_ABORTIFHUNG as u32,
            2000,
            None,
        )
        .0 != 0
    };
    // The dialog goes to the folder a moment later (15 to 45 ms for a local folder); then it
    // empties the box or puts its own file name back, and the typed text can follow. In the
    // folder it shows already the path stays in the box, so the wait is short then.
    if !took {
        // The command may still wait in the dialog, or wait inside it before the box is read.
        tracing::info!(
            "dialog: an old-style dialog did not finish OK in time; the folder stays in its file name box"
        );
        return JumpOutcome::OkPending;
    }
    let wait = Duration::from_millis(if maybe_there { 300 } else { 1500 });
    let start = Instant::now();
    let mut went = false;
    // A dialog that leaves the path in its box says by its "Look in" list that it went (a
    // list that showed the folder's name before the jump says nothing).
    let by_look_in = !maybe_there && keeps_typed_folder(dlg, edit);
    while !went && start.elapsed() < wait {
        std::thread::sleep(Duration::from_millis(15));
        went =
            !window_text(edit).eq_ignore_ascii_case(path) || (by_look_in && dialog_shows(dlg, dir));
    }
    let outcome = if went {
        JumpOutcome::Done
    } else {
        JumpOutcome::Unconfirmed
    };
    set_text(edit, &typed);
    put_back_focus(dlg, focus, selection);
    // SAFETY: plain FFI call.
    let name_box = unsafe { GetDlgCtrlID(edit) };
    tracing::info!(
        name_box,
        went,
        maybe_there,
        by_look_in,
        ms = start.elapsed().as_millis() as u64,
        typed_chars = typed.chars().count(),
        "dialog: folder typed into the file name box of an old-style dialog"
    );
    outcome
}

/// The file-system folder an Explorer window shows: the active tab's on Windows 11 (the first
/// tab window in z-order). `None` for places with no folder behind them (This PC, Home, a
/// library) or when Explorer does not answer; the reason goes to the log. COM must be
/// initialized on the calling thread.
pub fn explorer_folder(top: HWND) -> Option<PathBuf> {
    match explorer_folder_inner(top) {
        Ok(p) => Some(p),
        Err(why) => {
            tracing::info!(top = top.0 as isize, why, "Explorer folder not read");
            None
        }
    }
}

fn explorer_folder_inner(top: HWND) -> Result<PathBuf, String> {
    let tab_class = to_wide("ShellTabWindowClass");
    // SAFETY: plain FFI call; a missing tab window is a null handle.
    let active_tab =
        unsafe { FindWindowExW(Some(top), None, PCWSTR(tab_class.as_ptr()), PCWSTR::null()) };
    let mut seen = Vec::new();
    // SAFETY: COM calls on interfaces this function owns; every result is checked.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL as u32)
            .map_err(|e| format!("ShellWindows: {e}"))?;
        let count = windows.Count().map_err(|e| format!("Count: {e}"))?;
        for i in 0..count {
            let mut index = VARIANT::default();
            (*index.Anonymous.Anonymous).vt = VARTYPE(VT_I4 as u16);
            (*index.Anonymous.Anonymous).Anonymous.lVal = i;
            let item = match windows.Item(&index) {
                Ok(item) => item,
                Err(e) => {
                    seen.push(format!("{i}: Item {e}"));
                    continue;
                }
            };
            let browser = match item
                .cast::<IServiceProvider>()
                .and_then(|sp| sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser))
            {
                Ok(b) => b,
                Err(e) => {
                    seen.push(format!("{i}: IShellBrowser {e}"));
                    continue;
                }
            };
            let hwnd = match browser.cast::<IOleWindow>().and_then(|w| w.GetWindow()) {
                Ok(h) => h,
                Err(e) => {
                    seen.push(format!("{i}: GetWindow {e}"));
                    continue;
                }
            };
            // Each tab is its own item; the window is the tab (Windows 11) or the frame.
            if hwnd != top && (active_tab.0.is_null() || hwnd != active_tab) {
                seen.push(format!("{i}: window {}", hwnd.0 as isize));
                continue;
            }
            let view = browser
                .QueryActiveShellView()
                .map_err(|e| format!("QueryActiveShellView: {e}"))?;
            let folder: IShellItem = view
                .cast::<IFolderView>()
                .and_then(|v| v.GetFolder())
                .map_err(|e| format!("IFolderView::GetFolder: {e}"))?;
            let name = folder
                .GetDisplayName(SIGDN_FILESYSPATH)
                .map_err(|e| format!("no file-system path: {e}"))?;
            let path = crate::shell::take_string(name);
            if path.is_empty() {
                return Err("empty path".into());
            }
            return Ok(PathBuf::from(path));
        }
    }
    Err(format!(
        "no window matched (tab {}): {}",
        active_tab.0 as isize,
        seen.join("; ")
    ))
}

/// After an 打开文件所在的位置: Windows opens a folder that has no saved view (no shell bag) with
/// the item focused and not selected, whoever asks (explorer /select, SHOpenFolderAndSelectItems,
/// a shortcut's own verb), and selects it only on the next opening (2026-11-16, Windows 11 24H2
/// and Server 2025). For up to 5 s a short-lived thread looks for a new Explorer window (or
/// tab) of the file's folder, one not in `before` ([`explorer_windows`] just before the open);
/// once its view has items and the file is not the selection, it selects the file as /select
/// would, and it is done when the file itself is selected. `link`: `file` is a shortcut whose
/// target is meant (read on that thread).
pub fn select_after_open(file: PathBuf, link: bool, before: Vec<isize>) {
    let spawned = std::thread::Builder::new()
        .name("open-location".into())
        .spawn(move || {
            let started = Instant::now();
            let outcome = match crate::com::StaGuard::init() {
                Err(e) => format!("no COM: {e}"),
                Ok(_com) => {
                    let target = if link {
                        crate::shell::shortcut_target_expanded(&file)
                    } else {
                        Some(file.clone())
                    };
                    let mut asked = false;
                    match target {
                        None => "the shortcut has no target path".to_string(),
                        Some(t) => loop {
                            match select_once(&t, &before, &mut asked) {
                                Ok(done) => break done.to_string(),
                                Err(why) if started.elapsed() > Duration::from_secs(5) => break why,
                                Err(_) => std::thread::sleep(Duration::from_millis(200)),
                            }
                        },
                    }
                }
            };
            let ms = started.elapsed().as_millis() as u64;
            tracing::info!(file = %file.display(), link, outcome, ms, "open file location: selection checked");
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "open file location: no thread for the selection check");
    }
}

/// The Explorer windows and tabs there are now (their handles): the ones
/// [`select_after_open`] leaves alone.
pub fn explorer_windows() -> Vec<isize> {
    let tab = to_wide("ShellTabWindowClass");
    let mut all = Vec::new();
    for top in crate::desktop::windows_of_class("CabinetWClass") {
        all.push(top.0 as isize);
        let mut after = None;
        loop {
            // SAFETY: plain FFI enumeration; the string outlives the call.
            let t =
                unsafe { FindWindowExW(Some(top), after, PCWSTR(tab.as_ptr()), PCWSTR::null()) };
            if t.0.is_null() {
                break;
            }
            all.push(t.0 as isize);
            after = Some(t);
        }
    }
    all
}

/// Whether the selection of `view` is `file` alone.
fn selects(view: &IFolderView, file: &Path) -> bool {
    const SVGIO_SELECTION: u32 = 1;
    // SAFETY: COM calls on interfaces this function owns; every result is checked.
    unsafe {
        let Ok(items) = view.Items::<IShellItemArray>(SVGIO_SELECTION) else {
            return false;
        };
        let path = (items.GetItemAt(0))
            .and_then(|i| i.GetDisplayName(SIGDN_FILESYSPATH))
            .map(crate::shell::take_string);
        items.GetCount().is_ok_and(|n| n == 1)
            && path.is_ok_and(|p| p.eq_ignore_ascii_case(&file.to_string_lossy()))
    }
}

/// One look for `file`'s folder among the Explorer windows not in `before`: what was found when
/// it is done, an error (the last reason) while the window or its items are not there yet, or
/// the file is not yet the selection. `asked`: PecoFence selected it before.
fn select_once(file: &Path, before: &[isize], asked: &mut bool) -> Result<&'static str, String> {
    const SVGIO_ALLVIEW: u32 = 2;
    // SVSI_SELECT | SVSI_DESELECTOTHERS | SVSI_ENSUREVISIBLE | SVSI_FOCUSED
    const SVSI_AS_SELECT: SVSIF = 0x1 | 0x4 | 0x8 | 0x10;
    let folder = file.parent().ok_or("no parent folder")?;
    // SAFETY: COM calls on interfaces this function owns; every result is checked; the id list
    // is freed after its last use.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL as u32)
            .map_err(|e| format!("ShellWindows: {e}"))?;
        let count = windows.Count().map_err(|e| format!("Count: {e}"))?;
        for i in 0..count {
            let mut index = VARIANT::default();
            (*index.Anonymous.Anonymous).vt = VARTYPE(VT_I4 as u16);
            (*index.Anonymous.Anonymous).Anonymous.lVal = i;
            let Ok(browser) = windows
                .Item(&index)
                .and_then(|item| item.cast::<IServiceProvider>())
                .and_then(|sp| sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser))
            else {
                continue;
            };
            let hwnd = browser.cast::<IOleWindow>().and_then(|w| w.GetWindow());
            if hwnd.is_ok_and(|h| before.contains(&(h.0 as isize))) {
                continue;
            }
            let Ok(view) = browser.QueryActiveShellView() else {
                continue;
            };
            let Ok(fv) = view.cast::<IFolderView>() else {
                continue;
            };
            let shown = fv
                .GetFolder::<IShellItem>()
                .and_then(|f| f.GetDisplayName(SIGDN_FILESYSPATH))
                .map(crate::shell::take_string)
                .unwrap_or_default();
            if !shown.eq_ignore_ascii_case(&folder.to_string_lossy()) {
                continue;
            }
            if fv.ItemCount(SVGIO_ALLVIEW).unwrap_or(0) == 0 {
                return Err("the folder's items are not there yet".into());
            }
            if selects(&fv, file) {
                return Ok(if *asked {
                    "PecoFence selected it"
                } else {
                    "Windows selected it"
                });
            }
            let w = to_wide(&file.to_string_lossy());
            let mut pidl: LPITEMIDLIST = std::ptr::null_mut();
            let hr = SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut pidl, SFGAOF(0), None);
            if hr.is_err() || pidl.is_null() {
                return Err(format!("SHParseDisplayName: {hr:?}"));
            }
            let hr = view.SelectItem(ILFindLastID(pidl), SVSI_AS_SELECT);
            ILFree(Some(pidl));
            *asked |= hr.is_ok();
            // The next look confirms that the file itself is selected.
            return Err(format!("not the selection yet; SelectItem: {hr:?}"));
        }
    }
    Err(format!("no new Explorer window of {}", folder.display()))
}

/// What a common file dialog is for, told apart by its file name box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    /// 打开: the file name box is the combo box 1148.
    Open,
    /// 另存为: the file name box is edit 1001 inside a combo box.
    Save,
    /// 选择文件夹: neither (its "Folder:" box would choose the folder at once).
    Folder,
    /// An old-style dialog (no address bar): 打开 and 另存为 look the same from outside.
    Old,
}

fn file_name_box(dlg: HWND) -> (DialogKind, Option<HWND>) {
    if child_of_class(dlg, "Address Band Root").is_none() {
        return (DialogKind::Old, old_name_box(dlg));
    }
    // SAFETY: plain FFI calls on another process's windows (read-only).
    unsafe {
        let combo = GetDlgItem(Some(dlg), 1148);
        if !combo.0.is_null() {
            let edit = if class_name(combo) == "Edit" {
                Some(combo)
            } else {
                child_of_class(combo, "Edit")
            };
            return (DialogKind::Open, edit);
        }
        let save = descendants(dlg).into_iter().find(|&h| {
            class_name(h) == "Edit"
                && GetDlgCtrlID(h) == 1001
                && class_name(GetParent(h)) == "ComboBox"
        });
        match save {
            Some(e) => (DialogKind::Save, Some(e)),
            None => (DialogKind::Folder, None),
        }
    }
}

pub fn dialog_kind(dlg: HWND) -> DialogKind {
    file_name_box(dlg).0
}

fn set_text(edit: HWND, text: &str) {
    let wide = to_wide(text);
    // SAFETY: WM_SETTEXT with a NUL-terminated buffer that outlives the call.
    unsafe {
        let _ = SendMessageTimeoutW(
            edit,
            WM_SETTEXT as u32,
            WPARAM(0),
            LPARAM(wide.as_ptr() as isize),
            SMTO_ABORTIFHUNG as u32,
            1000,
            None,
        );
    }
}

/// Hands `path` to dialog `dlg` as Enter in Listary's search does: a folder opens in the
/// dialog; a file is opened by an Open dialog, and in a Save dialog its folder opens with its
/// name in the file name box (the user still confirms). A Select Folder dialog goes to the
/// file's folder. An old-style dialog takes a file as a Save dialog does, as it may be one.
/// Blocks like [`jump`]: call it on a worker thread.
pub fn choose(dlg: HWND, path: &Path, is_folder: bool) -> JumpOutcome {
    // The file name box expands `%NAME%` as the address bar does.
    if expands_variables(&path.to_string_lossy()) {
        return JumpOutcome::VariableInPath;
    }
    if is_folder {
        return jump(dlg, path);
    }
    let (kind, edit) = file_name_box(dlg);
    match (kind, edit) {
        (DialogKind::Open, Some(edit)) => {
            set_text(edit, &path.to_string_lossy());
            // SAFETY: a plain posted command: the Open button (IDOK).
            unsafe {
                let _ = PostMessageW(Some(dlg), WM_COMMAND as u32, WPARAM(1), LPARAM(0));
            }
            JumpOutcome::Done
        }
        (DialogKind::Save | DialogKind::Old, Some(edit)) => {
            let Some(dir) = path.parent() else {
                return JumpOutcome::NoAddressBar;
            };
            let outcome = jump(dlg, dir);
            // After an OK command that may still read the box, a file name there would be
            // opened or saved.
            if outcome != JumpOutcome::OkPending
                && let Some(name) = path.file_name()
            {
                set_text(edit, &name.to_string_lossy());
            }
            outcome
        }
        _ => match path.parent() {
            Some(dir) => jump(dlg, dir),
            None => JumpOutcome::NoAddressBar,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_open_button_makes_autodesks_dialog_a_file_dialog() {
        for label in [
            "&Open",
            "Open",
            "打开(&O)",
            "開く(&O)",
            "Ö&ffnen",
            "  ouvrir ",
        ] {
            assert!(says_open(label), "{label}");
        }
        // The save kind writes the file at OK; an unknown word is left alone too.
        for label in [
            "&Save",
            "保存(&S)",
            "Speichern",
            "OK",
            "",
            "Open file",
            "Select",
        ] {
            assert!(!says_open(label), "{label}");
        }
    }

    #[test]
    fn address_text_matches_its_folder() {
        let dir = Path::new(r"C:\Users\me\Documents");
        assert!(shows_folder(r"Address: C:\Users\me\Documents", dir));
        assert!(shows_folder(r"地址: c:\users\me\documents\", dir));
        assert!(shows_folder("地址\u{FF1A}C:\\Users\\me\\Documents", dir));
        assert!(!shows_folder(r"Address: C:\Users\me\My Documents", dir));
        assert!(!shows_folder(r"Address: C:\Users\me", dir));
        assert!(shows_folder(r"Address: C:\", Path::new(r"C:\")));
    }

    #[test]
    fn variables_between_percent_signs() {
        // SAFETY: the test sets a variable of its own; no other test reads it.
        unsafe { std::env::set_var("PF_TEST_VAR", "x") };
        assert!(expands_variables(r"C:\pf\pct %PF_TEST_VAR% and #hash"));
        assert!(expands_variables(r"C:\a%b\%PF_TEST_VAR%\c"));
        assert!(!expands_variables(r"C:\pf\50% off"));
        assert!(!expands_variables(r"C:\pf\%PF_NO_SUCH_VAR_HERE%"));
        assert!(!expands_variables(r"C:\pf\%%"));
    }
}
