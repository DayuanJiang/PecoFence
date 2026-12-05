//! Explorer's own context menu (`IContextMenu`) for one or more file-system items, merged into a
//! popup menu we own (plan §10.3 task 16: 发送到 / 复制 / 删除 / 固定 … come from the shell).
//!
//! Shell extensions need a few menu messages routed back to them (`WM_INITMENUPOPUP` for lazy
//! submenus such as "Send to", owner-draw messages, `WM_MENUCHAR`). The window procedure calls
//! [`forward_menu_message`] first, which forwards to the menu that is currently being tracked.

use crate::bindings::*;
use crate::wide::to_wide;
use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows_core::{Error, Interface, PCSTR, PCWSTR, PWSTR, Result};

const WM_MENUCHAR: u32 = 0x0120;
/// `GCS_VERBW`: ask `GetCommandString` for the canonical verb as UTF-16.
const GCS_VERBW: u32 = 0x0004;
/// `CMF_OPTIMIZEFORINVOKE`: the menu is not shown, a verb is invoked by name right after.
const CMF_OPTIMIZEFORINVOKE: u32 = 0x0800;
/// `CMF_ASYNCVERBSTATE`: File Explorer builds the classic menu of an icon with it. Windows
/// then asks a packaged app's command for its state without leave to be slow: one that fails
/// has no row (Bandizip's packaged entry, made for the Windows 11 menu); one that answers
/// E_PENDING gets a grey row and is asked again with leave once the menu is up.
const CMF_ASYNCVERBSTATE: u32 = 0x0400;

thread_local! {
    /// The shell menu currently shown by `TrackPopupMenuEx` on this thread (at most one).
    static ACTIVE: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}

/// Where `prepare_handler_cache` is: not started, running, or done (whatever its outcome).
static CACHE_STATE: AtomicU8 = AtomicU8::new(CACHE_NOT_STARTED);
const CACHE_NOT_STARTED: u8 = 0;
const CACHE_RUNNING: u8 = 1;
const CACHE_DONE: u8 = 2;
/// A menu built while `prepare_handler_cache` still runs waits this long for it at most.
const CACHE_WAIT: Duration = Duration::from_secs(2);
/// `prepare_handler_cache` got the cache started (its library icon came back).
static CACHE_READY: AtomicBool = AtomicBool::new(false);

/// The thread on which `prewarm` is building its menu, 0 when none is.
static PREWARM_THREAD: AtomicU32 = AtomicU32::new(0);

/// The thread that has Windows make a menu object or its entries right now, 0 when none does.
static HANDLER_TURN: AtomicU32 = AtomicU32::new(0);
/// A thread that kept its turn for longer than `TURN_WAIT`: no one waits for it again.
static TURN_OVERDUE: AtomicU32 = AtomicU32::new(0);
/// The longest a caller waits for another thread's turn.
const TURN_WAIT: Duration = Duration::from_secs(2);

/// One thread at a time has Windows create the menu extensions of the installed programs:
/// held around each call that binds Windows' menu object or fills it (`BindToHandler`,
/// `QueryContextMenu`), on whatever thread: the UI thread (an icon's menu, the menu of a
/// search result, a verb by name, the "runas" check of a shortcut to a shell item), the
/// start's worker (`prewarm`) and the worker that runs such a shortcut as administrator.
/// TortoiseSVN's extension starts its libraries in `DllGetClassObject` with a counter that is
/// not safe for two threads right after its DLLs were loaded: the second thread reads through
/// a null pointer and the process ends with 0xc0000005 (found 2026-12-05 in the unit tests,
/// see `one_shell_menu_test_at_a_time`). In the program that needed a right-click in the
/// tenth of a second in which the start's worker builds its menu.
///
/// The wait ends after `TURN_WAIT` whatever the other thread does (an extension that hangs
/// there), and that thread is not waited for again. While it waits a thread answers the calls
/// other threads send to its windows (`answer_sent_messages`), so an extension on the other
/// thread that sends a message to a PecoFence window does not wait for this wait to end. The
/// turn is not kept while a chosen entry runs or while the menu shows. A thread that has the
/// turn takes it again at no cost (a menu message that comes in while it builds a menu).
struct HandlerTurn(bool);

impl HandlerTurn {
    fn take(by: &'static str) -> Self {
        // SAFETY: plain FFI call.
        let me = unsafe { GetCurrentThreadId() };
        let started = Instant::now();
        let mut waited_for = 0;
        let mut for_prewarm = false;
        let mut gave_up = false;
        let mine = loop {
            match HANDLER_TURN.compare_exchange(0, me, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => break true,
                Err(holder) if holder == me => break false,
                Err(holder) => {
                    if TURN_OVERDUE.load(Ordering::Acquire) == holder {
                        break false;
                    }
                    waited_for = holder;
                    for_prewarm |= PREWARM_THREAD.load(Ordering::Relaxed) == holder;
                    if started.elapsed() >= TURN_WAIT {
                        TURN_OVERDUE.store(holder, Ordering::Release);
                        gave_up = true;
                        break false;
                    }
                    answer_sent_messages();
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        };
        if waited_for != 0 {
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            if gave_up {
                tracing::warn!(
                    ms,
                    by,
                    for_prewarm,
                    on_prewarm = prewarming_here(),
                    "shell menu: another thread has had Windows build a menu for too long; this one goes on beside it and no later one waits for it"
                );
            } else {
                tracing::info!(
                    ms,
                    by,
                    for_prewarm,
                    on_prewarm = prewarming_here(),
                    "shell menu: waited for its turn while another thread had Windows build a menu"
                );
            }
        }
        Self(mine)
    }
}

impl Drop for HandlerTurn {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: plain FFI call.
            let me = unsafe { GetCurrentThreadId() };
            let _ = TURN_OVERDUE.compare_exchange(me, 0, Ordering::AcqRel, Ordering::Acquire);
            HANDLER_TURN.store(0, Ordering::Release);
        }
    }
}

/// Lets Windows run the calls other threads sent to this thread's windows (`SendMessage` from
/// another thread waits until the window's thread asks for messages). No posted message is
/// taken out or handled.
fn answer_sent_messages() {
    const PM_NOREMOVE: u32 = 0;
    const PM_QS_SENDMESSAGE: u32 = 0x0040 << 16;
    let mut msg = MSG::default();
    // SAFETY: a live out value; with these flags Windows only delivers sent messages.
    unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
    }
}

/// Whether the calling thread is `prewarm`'s, in the middle of its menu: a crash here is a
/// crash while Windows' menu for a file was built, as at a right-click (crashlog's line
/// says `command=Prewarm`).
pub(crate) fn prewarming_here() -> bool {
    // SAFETY: plain FFI call.
    PREWARM_THREAD.load(Ordering::Relaxed) == unsafe { GetCurrentThreadId() }
}

/// The shell's context menu object for a set of items plus the command-id range it was given.
pub struct ShellContextMenu {
    menu: IContextMenu,
    first: u32,
    end: u32,
    /// Dropped after `menu`: the Work Folders extension stays out until the handler is gone.
    _work_folders_out: WorkFoldersOut,
}

impl ShellContextMenu {
    /// Binds Explorer's context-menu handler for `paths` (all must exist; unknown ones are skipped).
    pub fn for_paths(paths: &[&Path]) -> Result<Self> {
        if paths.is_empty() {
            return Err(Error::from_hresult(E_INVALIDARG));
        }
        let work_folders_out = WorkFoldersOut::new();
        let pidls = id_lists_for(paths);
        let bound = (|| -> Result<IContextMenu> {
            if pidls.is_empty() {
                return Err(Error::from_hresult(E_FAIL));
            }
            let _turn = HandlerTurn::take("bind");
            // SAFETY: the array copies the id lists; BHID_SFUIObject yields the UI object of the
            // common parent folder for all items.
            unsafe {
                let array: IShellItemArray = SHCreateShellItemArrayFromIDLists(&pidls)?;
                array.BindToHandler(None, &BHID_SFUIObject)
            }
        })();
        for p in pidls {
            // SAFETY: each pidl came from `id_lists_for`.
            unsafe { ILFree(Some(p)) };
        }
        Ok(Self {
            menu: bound?,
            first: 0,
            end: 0,
            _work_folders_out: work_folders_out,
        })
    }

    /// Binds Explorer's context-menu handler for the single item an id list names, the way
    /// [`for_paths`](Self::for_paths) does for file paths. Used for a shortcut whose target is a
    /// shell item rather than a file (a packaged app in the AppsFolder, which has no file-system
    /// path). The array copies the id list; the caller keeps ownership of `pidl`.
    pub fn for_idlist(pidl: *const ITEMIDLIST) -> Result<Self> {
        if pidl.is_null() {
            return Err(Error::from_hresult(E_INVALIDARG));
        }
        let work_folders_out = WorkFoldersOut::new();
        let pidls = [pidl as LPCITEMIDLIST];
        let turn = HandlerTurn::take("bind");
        // SAFETY: the array copies the id list; BHID_SFUIObject yields its UI object.
        let menu = unsafe {
            let array: IShellItemArray = SHCreateShellItemArrayFromIDLists(&pidls)?;
            array.BindToHandler(None, &BHID_SFUIObject)
        };
        drop(turn);
        Ok(Self {
            menu: menu?,
            first: 0,
            end: 0,
            _work_folders_out: work_folders_out,
        })
    }

    /// Whether the item offers a top-level command whose canonical verb is `verb` (ASCII case
    /// insensitive), e.g. `runas` for "Run as administrator". The menu is prepared for invoking
    /// only (`CMF_OPTIMIZEFORINVOKE`) and thrown away: it is not shown. Packaged apps that cannot
    /// be elevated simply do not list the verb, so this answers "may it be elevated?" without
    /// assuming every packaged app can.
    pub fn has_verb(&self, verb: &str) -> bool {
        // SAFETY: temporary menu owned and destroyed here.
        let hmenu = unsafe { CreatePopupMenu() };
        let found = (|| {
            let turn = HandlerTurn::take("verb check");
            // SAFETY: hmenu is the menu created above.
            let hr = unsafe {
                self.menu
                    .QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_OPTIMIZEFORINVOKE)
            };
            drop(turn);
            crate::fpu::restore("QueryContextMenu");
            if hr.is_err() {
                return false;
            }
            let count = (hr.0 as u32) & 0xFFFF;
            (0..count).any(|i| {
                let mut buf = [0u16; 128];
                // SAFETY: buffer size passed in characters; the W variant writes UTF-16.
                let hr = unsafe {
                    self.menu.GetCommandString(
                        i as usize,
                        GCS_VERBW,
                        None,
                        buf.as_mut_ptr() as *mut i8,
                        buf.len() as u32,
                    )
                };
                if hr.is_err() {
                    return false;
                }
                let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                String::from_utf16_lossy(&buf[..n]).eq_ignore_ascii_case(verb)
            })
        })();
        // SAFETY: we own the menu.
        let _ = unsafe { DestroyMenu(hmenu) };
        found
    }

    /// Appends the shell's items to `hmenu` at position `index`, using ids in `first..=last`.
    /// Returns how many ids were used. The menu becomes the thread's active shell menu until drop.
    pub fn populate(
        &mut self,
        hmenu: HMENU,
        index: u32,
        first: u32,
        last: u32,
        extended: bool,
    ) -> Result<u32> {
        let mut flags = CMF_NORMAL as u32 | CMF_ASYNCVERBSTATE;
        if extended {
            flags |= CMF_EXTENDEDVERBS as u32;
        }
        wait_for_handler_cache();
        let turn = HandlerTurn::take("menu");
        // SAFETY: hmenu is a valid menu owned by the caller.
        let hr = unsafe { self.menu.QueryContextMenu(hmenu, index, first, last, flags) };
        drop(turn);
        crate::fpu::restore("QueryContextMenu");
        if hr.is_err() {
            return Err(Error::from_hresult(hr));
        }
        let count = (hr.0 as u32) & 0xFFFF;
        self.first = first;
        self.end = first + count;
        ACTIVE.with(|a| *a.borrow_mut() = Some(self.menu.clone()));
        Ok(count)
    }

    /// Removes the shell's top-level items whose canonical verb is one of `verbs` (ASCII case
    /// insensitive): commands the host menu already offers under its own label. Returns how
    /// many went; tidy the separators afterwards.
    pub fn remove_verbs(&self, hmenu: HMENU, verbs: &[&str]) -> u32 {
        let mut removed = 0;
        // SAFETY: plain FFI calls on the caller's menu; positions are walked from the end, so
        // removing one never shifts a position still to be visited.
        unsafe {
            for pos in (0..GetMenuItemCount(Some(hmenu)).max(0)).rev() {
                let id = GetMenuItemID(hmenu, pos);
                if self
                    .verb(id)
                    .is_some_and(|v| verbs.iter().any(|w| v.eq_ignore_ascii_case(w)))
                {
                    let _ = RemoveMenu(hmenu, pos as u32, MF_BYPOSITION as u32);
                    removed += 1;
                }
            }
        }
        removed
    }

    /// The menu was shown and has closed, and the caller keeps this object for a while:
    /// menu messages are no longer routed to it.
    pub fn rest(&self) {
        self.leave_active();
    }

    fn leave_active(&self) {
        ACTIVE.with(|a| {
            let mut slot = a.borrow_mut();
            if slot
                .as_ref()
                .is_some_and(|m| m.as_raw() == self.menu.as_raw())
            {
                *slot = None;
            }
        });
    }

    /// Canonical verbs of the shell's top-level items in `hmenu`, in menu order; items without
    /// one (submenus such as 发送到, most extensions) are left out.
    pub fn verbs(&self, hmenu: HMENU) -> Vec<String> {
        // SAFETY: plain FFI calls on the caller's menu.
        unsafe {
            (0..GetMenuItemCount(Some(hmenu)).max(0))
                .filter_map(|pos| self.verb(GetMenuItemID(hmenu, pos)))
                .collect()
        }
    }

    /// True when `cmd` (as returned by `TrackPopupMenuEx`) belongs to the shell's range.
    pub fn contains(&self, cmd: u32) -> bool {
        self.end > self.first && cmd >= self.first && cmd < self.end
    }

    /// Canonical verb of a shell command (e.g. `delete`, `properties`, `rename`), if it has one.
    pub fn verb(&self, cmd: u32) -> Option<String> {
        if !self.contains(cmd) {
            return None;
        }
        let mut buf = [0u16; 128];
        // SAFETY: buffer size passed in characters; the W variant writes UTF-16.
        let hr = unsafe {
            self.menu.GetCommandString(
                (cmd - self.first) as usize,
                GCS_VERBW,
                None,
                buf.as_mut_ptr() as *mut i8,
                buf.len() as u32,
            )
        };
        if hr.is_err() {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }

    /// Executes a shell command chosen from the menu, with what Explorer's own view hands
    /// to it (read from a menu extension on the desktop's menu: the view's folder as the
    /// directory). `shift` sets `CMIC_MASK_SHIFT_DOWN`, which Explorer's verbs
    /// honour the way the keyboard does (e.g. `delete` skips the Recycle Bin).
    ///
    /// `directory` is the folder the items are in. Windows fills `%W` of a registry verb's
    /// command line from it and starts the verb's program there; without it a command with
    /// `%W` ended in Windows' box "This file does not have an app associated with it" (0x80070483), and every other
    /// program started in PecoFence's own folder.
    ///
    /// Explorer also sets `CMIC_MASK_ASYNCOK` (0x100000). It is left out: tried, it changed
    /// nothing that could be measured. A DDE verb whose program takes three seconds to
    /// answer holds this call for three seconds with the flag and without it, and holds
    /// Explorer's desktop just as long.
    pub fn invoke(
        &self,
        cmd: u32,
        owner: HWND,
        pt: POINT,
        shift: bool,
        directory: Option<&Path>,
    ) -> Result<()> {
        if !self.contains(cmd) {
            return Err(Error::from_hresult(E_INVALIDARG));
        }
        let offset = (cmd - self.first) as usize;
        let mut mask = (CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE) as u32;
        if shift {
            mask |= CMIC_MASK_SHIFT_DOWN as u32;
        }
        // Both forms, as Explorer gives them: an extension that ignores the wide one reads
        // the other.
        let wide = directory.map(|d| to_wide(&d.to_string_lossy()));
        let ansi = wide.as_deref().map(ansi_of);
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: mask,
            hwnd: owner,
            // MAKEINTRESOURCE(offset): the low word carries the command offset.
            lpVerb: PCSTR(offset as *const u8),
            lpVerbW: PCWSTR(offset as *const u16),
            lpDirectory: PCSTR(ansi.as_ref().map_or(std::ptr::null(), |a| a.as_ptr())),
            lpDirectoryW: PCWSTR(wide.as_ref().map_or(std::ptr::null(), |w| w.as_ptr())),
            nShow: SW_SHOWNORMAL,
            ptInvoke: pt,
            ..Default::default()
        };
        // SAFETY: the EX struct starts with the base struct; cbSize tells the shell which one.
        let hr = unsafe {
            self.menu
                .InvokeCommand(&info as *const CMINVOKECOMMANDINFOEX as *const CMINVOKECOMMANDINFO)
        };
        crate::fpu::restore("InvokeCommand");
        hr.ok()
    }
}

/// `wide` (null-terminated UTF-16) in the system's ANSI code page, null-terminated.
fn ansi_of(wide: &[u16]) -> Vec<u8> {
    windows_core::link!("kernel32.dll" "system" fn WideCharToMultiByte(codepage: u32, flags: u32, wide: *const u16, wide_len: i32, out: *mut u8, out_len: i32, default_char: *const u8, used_default: *mut i32) -> i32);
    // SAFETY: `wide` ends in a null (length -1 says so); the first call measures, the second
    // writes at most that many bytes into a buffer of that size.
    unsafe {
        let p = wide.as_ptr();
        let n = WideCharToMultiByte(
            0,
            0,
            p,
            -1,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            std::ptr::null_mut(),
        );
        let mut out = vec![0u8; n.max(1) as usize];
        WideCharToMultiByte(
            0,
            0,
            p,
            -1,
            out.as_mut_ptr(),
            n,
            std::ptr::null(),
            std::ptr::null_mut(),
        );
        out
    }
}

impl ShellContextMenu {
    /// Runs the shell command whose canonical verb is `verb` (`properties`) without showing a
    /// menu, the way Explorer runs Alt+Enter on its selection: the menu is only prepared for
    /// invoking (CMF_OPTIMIZEFORINVOKE) and the verb goes by name. Building the whole menu to
    /// look the verb up took up to a second per key press on a PC with many menu extensions
    /// (feedback #108). The shell still loads every menu extension and calls it with that
    /// flag, so Delete, cut and copy go through `shell::delete_items` and
    /// `clipboard::set_files` instead. Fails when the items do not offer the verb. `shift` =
    /// Shift held.
    pub fn invoke_verb(&self, verb: &str, owner: HWND, pt: POINT, shift: bool) -> Result<()> {
        // SAFETY: temporary menu owned and destroyed here.
        let hmenu = unsafe { CreatePopupMenu() };
        let result = (|| -> Result<()> {
            // The turn is for the entries only: the verb below may show a window and take long.
            let turn = HandlerTurn::take("verb by name");
            // SAFETY: hmenu is the menu created above.
            let hr = unsafe {
                self.menu
                    .QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_OPTIMIZEFORINVOKE)
            };
            drop(turn);
            crate::fpu::restore("QueryContextMenu");
            if hr.is_err() {
                return Err(Error::from_hresult(hr));
            }
            let ansi: Vec<u8> = verb.bytes().chain(std::iter::once(0)).collect();
            let wide = to_wide(verb);
            let mut mask = (CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE) as u32;
            if shift {
                mask |= CMIC_MASK_SHIFT_DOWN as u32;
            }
            let info = CMINVOKECOMMANDINFOEX {
                cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: mask,
                hwnd: owner,
                lpVerb: PCSTR(ansi.as_ptr()),
                lpVerbW: PCWSTR(wide.as_ptr()),
                nShow: SW_SHOWNORMAL,
                ptInvoke: pt,
                ..Default::default()
            };
            // SAFETY: the verb strings outlive the call; the EX struct starts with the base
            // struct and cbSize tells the shell which one it is.
            let hr = unsafe {
                self.menu.InvokeCommand(
                    &info as *const CMINVOKECOMMANDINFOEX as *const CMINVOKECOMMANDINFO,
                )
            };
            crate::fpu::restore("InvokeCommand");
            hr.ok()
        })();
        // SAFETY: we own the menu.
        let _ = unsafe { DestroyMenu(hmenu) };
        result
    }
}

impl Drop for ShellContextMenu {
    fn drop(&mut self) {
        self.leave_active();
    }
}

/// Makes the shell start its item handler cache now, on a worker thread, so that no item menu
/// has to start it. The shell starts that cache on a thread of its own the first time a
/// process needs it, and the caller waits for that thread without answering messages
/// (SHCreateThread with CTF_WAIT_NO_REENTRANCY). In a folder's first menu that happened inside
/// a menu extension's DLL initialization, with the loader lock held: the extension created a
/// window there (Baidu Netdisk's YunShellExt on the PC where it was reproduced), which ran the
/// pending update of Windows' 「包含到库中」 helper and its library icons. The new thread could
/// never start, and PecoFence froze for good at its first folder right-click (feedback #103,
/// #109). A library's icon starts the cache the same way without loading any menu extension;
/// building a menu here instead would load them all and could stop this worker the same way.
pub fn prepare_handler_cache() {
    // Windows' own libraries; a PC may lack some of them, and their file names are English
    // in every display language.
    const LIBRARIES: [&str; 4] = ["Documents", "Pictures", "Music", "Videos"];
    CACHE_STATE.store(CACHE_RUNNING, Ordering::Release);
    let spawned = std::thread::Builder::new()
        .name("shell handler cache".into())
        .spawn(|| {
            let _sta = crate::com::OleGuard::init();
            let started = Instant::now();
            let mut outcome = Err(Error::from_hresult(E_FAIL));
            for name in LIBRARIES {
                let path = format!("::{{031E4825-7B94-4DC3-B131-E946B44C8DD5}}\\{name}.library-ms");
                outcome = crate::shell::shell_image(Path::new(&path), 32, true).map(|_| name);
                if outcome.is_ok() {
                    break;
                }
            }
            let ms = started.elapsed().as_millis() as u64;
            CACHE_READY.store(outcome.is_ok(), Ordering::Release);
            CACHE_STATE.store(CACHE_DONE, Ordering::Release);
            match outcome {
                Ok(library) => tracing::info!(ms, library, "shell handler cache prepared"),
                Err(e) => tracing::warn!(ms, error = %e, "shell handler cache not prepared"),
            }
        });
    if let Err(e) = spawned {
        CACHE_STATE.store(CACHE_DONE, Ordering::Release);
        tracing::warn!(error = %e, "shell handler cache thread failed to start");
    }
}

/// Builds the shell's menu for one file once on a worker thread, `after` from now, and
/// drops it unseen: the first item menu after a start loads every menu extension of the
/// installed programs, which took 0.5 to 0.9 s on a PC with many of them (the later menus 60 to
/// 180 ms), and that loading is done here instead. The modules it loaded are pinned: the
/// worker's COM apartment would unload the extensions again when it ends, while those the UI
/// thread loads stay anyway. Only once `prepare_handler_cache` got the handler cache started,
/// and only for a file: a folder's menu runs Windows' 「包含到库中」 helper, where the 0.2.4
/// freeze started (see there). A shortcut's menu is built from its target's, so a shortcut to
/// a folder is a folder here: `pick` chooses the file on the worker (it may read shortcut
/// targets and ask the disk; COM is initialized), None when no file fits.
/// One file and no more: 0.5.2 went on to one file of each other kind in the fences, and a
/// kind's own handlers then ran two seconds after every start without the user having touched
/// a file of that kind. Where one of them faults (AutoCAD's property handler for its
/// drawings, feedback #269) the run ended there, and the next one left Windows' part out of
/// every item menu.
pub fn prewarm(
    pick: impl FnOnce() -> Option<std::path::PathBuf> + Send + 'static,
    after: Duration,
) {
    let spawned = std::thread::Builder::new()
        .name("shell menu prewarm".into())
        .spawn(move || {
            std::thread::sleep(after);
            wait_for_handler_cache();
            if !CACHE_READY.load(Ordering::Acquire) {
                tracing::info!("shell menu not prewarmed: the handler cache is not prepared");
                return;
            }
            let _sta = crate::com::OleGuard::init();
            let Some(path) = pick() else {
                tracing::info!("shell menu not prewarmed: no file on the desktop fits");
                return;
            };
            let _loads = LoadWatch::new("Prewarm");
            let started = Instant::now();
            let before = loaded_modules();
            // SAFETY: plain FFI call.
            PREWARM_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
            let built = (|| -> Result<u32> {
                let mut menu = ShellContextMenu::for_paths(&[path.as_path()])?;
                // SAFETY: a menu of our own, destroyed below; ids as the item menu hands out.
                let hmenu = unsafe { CreatePopupMenu() };
                let n = menu.populate(hmenu, 0, 0x1000, 0x6FFF, false);
                // SAFETY: as above.
                let _ = unsafe { DestroyMenu(hmenu) };
                n
            })();
            PREWARM_THREAD.store(0, Ordering::Relaxed);
            let mut pinned = 0;
            for module in loaded_modules() {
                if before.contains(&module) {
                    continue;
                }
                let mut out = HMODULE::default();
                // SAFETY: `module` is the base address of a module loaded in this process.
                let ok = unsafe {
                    GetModuleHandleExW(
                        (GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN)
                            as u32,
                        PCWSTR(module.0 as *const u16),
                        &mut out,
                    )
                };
                pinned += ok.as_bool() as u32;
            }
            let ms = started.elapsed().as_millis() as u64;
            match built {
                Ok(shell_ids) => tracing::info!(ms, shell_ids, pinned, "shell menu prewarmed"),
                Err(e) => tracing::warn!(ms, pinned, error = %e, "shell menu prewarm failed"),
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "shell menu prewarm thread failed to start");
    }
}

/// Says in the log which modules of other programs an operation brought into this process:
/// `shell extension loaded module=RarExt64.dll by=ItemMenu`, once per module per run. Made
/// before the operation (an item menu, a launch, a cut or copy), it reports when dropped.
/// Every feedback log then tells which extensions that PC has and what loads them.
pub struct LoadWatch {
    by: &'static str,
    before: Vec<HMODULE>,
}

impl LoadWatch {
    pub fn new(by: &'static str) -> Self {
        Self {
            by,
            before: loaded_modules(),
        }
    }
}

impl Drop for LoadWatch {
    fn drop(&mut self) {
        static LOGGED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let by = self.by;
        for module in loaded_modules() {
            if self.before.contains(&module) {
                continue;
            }
            let path = crate::crashlog::module_path(Some(module));
            if crate::crashlog::module_owner(&path) != "other" {
                continue;
            }
            let file = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
            let mut logged = LOGGED.lock().unwrap_or_else(|e| e.into_inner());
            if logged.iter().any(|l| l.eq_ignore_ascii_case(&file)) {
                continue;
            }
            logged.push(file.clone());
            drop(logged);
            tracing::info!(module = %file, by, "shell extension loaded");
        }
    }
}

/// The modules loaded in this process (their base addresses).
fn loaded_modules() -> Vec<HMODULE> {
    windows_core::link!("kernel32.dll" "system" fn K32EnumProcessModules(process: HANDLE, modules: *mut HMODULE, cb: u32, needed: *mut u32) -> windows_core::BOOL);
    let mut modules = vec![HMODULE::default(); 2048];
    let mut needed = 0u32;
    // SAFETY: the buffer's size in bytes is passed; Windows fills at most that much.
    let ok = unsafe {
        K32EnumProcessModules(
            GetCurrentProcess(),
            modules.as_mut_ptr(),
            (modules.len() * size_of::<HMODULE>()) as u32,
            &mut needed,
        )
    };
    let n = if ok.as_bool() {
        needed as usize / size_of::<HMODULE>()
    } else {
        0
    };
    modules.truncate(n);
    modules
}

/// A menu built in the first moments after start, while `prepare_handler_cache` still runs
/// (146 ms on a desktop PC), waits for it: the menu could start the cache itself otherwise.
/// Waiting is safe here, as the caller holds no loader lock; it ends after `CACHE_WAIT` anyway.
fn wait_for_handler_cache() {
    if CACHE_STATE.load(Ordering::Acquire) != CACHE_RUNNING {
        return;
    }
    let started = Instant::now();
    while CACHE_STATE.load(Ordering::Acquire) == CACHE_RUNNING && started.elapsed() < CACHE_WAIT {
        std::thread::sleep(Duration::from_millis(10));
    }
    let ms = started.elapsed().as_millis() as u64;
    let ready = CACHE_STATE.load(Ordering::Acquire) == CACHE_DONE;
    tracing::info!(ms, ready, "shell menu waited for the shell handler cache");
}

/// The id lists of `paths` for one shell handler (unknown paths are skipped); free each with
/// `ILFree`. Items of the user's Desktop and of the Public Desktop have no common parent folder,
/// so for a selection with both the shell bound nothing (delete, cut, copy and Explorer's menu
/// did nothing); such a selection comes as items of the desktop itself, which merges the two
/// folders as Explorer's desktop does.
fn id_lists_for(paths: &[&Path]) -> Vec<LPCITEMIDLIST> {
    let parent = |p: &Path| p.parent().map(|d| d.to_string_lossy().to_lowercase());
    if paths.iter().any(|p| parent(p) != parent(paths[0]))
        && let Some(children) = desktop_children(paths)
    {
        return children;
    }
    // Many items of one folder: the folder is found once and each item by its name in it.
    // Parsing a full path walks down from the desktop every time: for 2,000 selected files
    // that was 1.0 of the 1.1 seconds the menu took, by name it is 0.07 s (stress round
    // 2026-11-27, menus-08). A small selection goes the old way.
    if paths.len() >= MANY_ITEMS
        && paths.iter().all(|p| parent(p) == parent(paths[0]))
        && let Some(children) = folder_children(paths)
    {
        return children;
    }
    let mut pidls: Vec<LPCITEMIDLIST> = Vec::with_capacity(paths.len());
    for p in paths {
        let w = to_wide(&p.to_string_lossy());
        let mut pidl: LPITEMIDLIST = std::ptr::null_mut();
        // SAFETY: string outlives the call; the caller frees the pidl.
        let hr =
            unsafe { SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut pidl, SFGAOF(0), None) };
        if hr.is_ok() && !pidl.is_null() {
            pidls.push(pidl as LPCITEMIDLIST);
        }
    }
    pidls
}

/// From this many items of one folder on, their id lists are made by name in the folder
/// ([`folder_children`]).
const MANY_ITEMS: usize = 16;

/// `paths`, all in one folder, as full id lists made of the folder's own and each item's
/// name in it, in their order; `None` when the folder cannot be bound or an item is not
/// found by its name (the caller parses the full paths then). Free each with `ILFree`.
fn folder_children(paths: &[&Path]) -> Option<Vec<LPCITEMIDLIST>> {
    windows_core::link!("shell32.dll" "system" fn ILCombine(pidl1: *const ITEMIDLIST, pidl2: *const ITEMIDLIST) -> LPITEMIDLIST);
    let started = Instant::now();
    let dir = to_wide(&paths.first()?.parent()?.to_string_lossy());
    let mut parent: LPITEMIDLIST = std::ptr::null_mut();
    // SAFETY: plain COM calls; every id list made here is handed out, or freed before leaving.
    unsafe {
        if SHParseDisplayName(PCWSTR(dir.as_ptr()), None, &mut parent, SFGAOF(0), None).is_err()
            || parent.is_null()
        {
            return None;
        }
        let mut found: Vec<LPCITEMIDLIST> = Vec::with_capacity(paths.len());
        let all = (|| {
            let folder: IShellFolder =
                SHGetDesktopFolder().ok()?.BindToObject(parent, None).ok()?;
            for p in paths {
                let name = to_wide(&p.file_name()?.to_string_lossy());
                let mut child: LPITEMIDLIST = std::ptr::null_mut();
                let mut attributes = 0u32;
                let hr = folder.ParseDisplayName(
                    HWND::default(),
                    None,
                    PCWSTR(name.as_ptr()),
                    None,
                    &mut child,
                    &mut attributes,
                );
                if hr.is_err() || child.is_null() {
                    return None;
                }
                let full = ILCombine(parent, child);
                ILFree(Some(child));
                if full.is_null() {
                    return None;
                }
                found.push(full as LPCITEMIDLIST);
            }
            Some(())
        })();
        ILFree(Some(parent));
        tracing::debug!(
            items = paths.len(),
            by_name = all.is_some(),
            us = started.elapsed().as_micros() as u64,
            "shell id lists of many items of one folder"
        );
        if all.is_none() {
            for p in found {
                ILFree(Some(p));
            }
            return None;
        }
        Some(found)
    }
}

/// `paths` as items of the desktop root, in their order; `None` unless the desktop lists all.
fn desktop_children(paths: &[&Path]) -> Option<Vec<LPCITEMIDLIST>> {
    let wanted: Vec<String> = paths
        .iter()
        .map(|p| p.to_string_lossy().to_lowercase())
        .collect();
    let mut found: Vec<LPCITEMIDLIST> = vec![std::ptr::null(); paths.len()];
    // SAFETY: plain COM calls; every child the enumerator hands out is kept in `found` or freed.
    unsafe {
        if let Ok(desktop) = SHGetDesktopFolder()
            && let Ok(items) = desktop.EnumObjects(
                HWND::default(),
                SHCONTF_FOLDERS | SHCONTF_NONFOLDERS | SHCONTF_INCLUDEHIDDEN,
            )
        {
            loop {
                let mut child: LPITEMIDLIST = std::ptr::null_mut();
                if items.Next(1, &mut child, None) != S_OK || child.is_null() {
                    break;
                }
                let mut name = STRRET::default();
                let mut parsing = PWSTR::null();
                let path = if desktop
                    .GetDisplayNameOf(child, SHGDN_FORPARSING, &mut name)
                    .is_ok()
                    && StrRetToStrW(&mut name, Some(child), &mut parsing).is_ok()
                {
                    crate::shell::take_string(parsing).to_lowercase()
                } else {
                    String::new()
                };
                match wanted.iter().position(|w| *w == path) {
                    Some(i) if found[i].is_null() => found[i] = child,
                    _ => ILFree(Some(child)),
                }
            }
        }
    }
    if found.iter().all(|p| !p.is_null()) {
        return Some(found);
    }
    for p in found.into_iter().filter(|p| !p.is_null()) {
        // SAFETY: from the enumerator above, freed once.
        unsafe { ILFree(Some(p)) };
    }
    None
}

/// Routes menu messages to the active shell menu. Returns the result to hand back to the system
/// when the shell handled the message; `None` otherwise (including when no shell menu is active).
pub fn forward_menu_message(msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
    const INITMENUPOPUP: u32 = WM_INITMENUPOPUP as u32;
    const DRAWITEM: u32 = WM_DRAWITEM as u32;
    const MEASUREITEM: u32 = WM_MEASUREITEM as u32;
    if !matches!(msg, INITMENUPOPUP | DRAWITEM | MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    let menu = ACTIVE.with(|a| a.borrow().clone())?;
    // SAFETY: plain COM calls on an interface we hold a reference to.
    unsafe {
        if let Ok(m3) = menu.cast::<IContextMenu3>() {
            let mut result = LRESULT(0);
            if m3
                .HandleMenuMsg2(msg, WPARAM(wparam), LPARAM(lparam), Some(&mut result))
                .is_ok()
            {
                return Some(result.0);
            }
        } else if let Ok(m2) = menu.cast::<IContextMenu2>()
            && m2
                .HandleMenuMsg(msg, WPARAM(wparam), LPARAM(lparam))
                .is_ok()
        {
            return Some(0);
        }
    }
    None
}

// ---- Windows' Work Folders menu extension stays out of this process

/// The class of Windows' 工作文件夹 (Work Folders) menu extension, WorkfoldersShell.dll.
/// Windows registers it for every file and folder (`*` and `Directory`,
/// `shellex\ContextMenuHandlers\WorkFolders`), and on Windows build 26100 every menu it is
/// asked for leaves a suspended thread behind, in Explorer's classic menu too: 300 item menus
/// took PecoFence from 30 to 326 threads and 6 MB more (stress round 2026-11-27, menus-01).
const WORK_FOLDERS_MENU: windows_core::GUID =
    windows_core::GUID::from_u128(0xE61BF828_5E63_4287_BEF1_60B1A4FDE0E3);

/// A class object that makes nothing: registered for a class in this process, it has COM
/// answer "no such class" where the shell asks for a menu extension, so the extension's DLL is
/// not even loaded and the rest of the menu comes as usual.
#[repr(C)]
struct RefusingFactory {
    vtbl: &'static RefusingFactoryVtbl,
}
#[repr(C)]
struct RefusingFactoryVtbl {
    query: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *const windows_core::GUID,
        *mut *mut core::ffi::c_void,
    ) -> windows_core::HRESULT,
    add_ref: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
    release: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
    create: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *mut core::ffi::c_void,
        *const windows_core::GUID,
        *mut *mut core::ffi::c_void,
    ) -> windows_core::HRESULT,
    lock: unsafe extern "system" fn(*mut core::ffi::c_void, i32) -> windows_core::HRESULT,
}
// SAFETY: the object is a pointer to a table of functions and never changes.
unsafe impl Sync for RefusingFactory {}
static REFUSING_FACTORY: RefusingFactory = RefusingFactory {
    vtbl: &RefusingFactoryVtbl {
        query: refusing_query,
        add_ref: refusing_count,
        release: refusing_count,
        create: refusing_create,
        lock: refusing_lock,
    },
};

unsafe extern "system" fn refusing_query(
    this: *mut core::ffi::c_void,
    iid: *const windows_core::GUID,
    out: *mut *mut core::ffi::c_void,
) -> windows_core::HRESULT {
    const IUNKNOWN: windows_core::GUID =
        windows_core::GUID::from_u128(0x00000000_0000_0000_C000_000000000046);
    const ICLASSFACTORY: windows_core::GUID =
        windows_core::GUID::from_u128(0x00000001_0000_0000_C000_000000000046);
    if out.is_null() || iid.is_null() {
        return windows_core::HRESULT(0x80004003_u32 as i32); // E_POINTER
    }
    // SAFETY: COM hands valid pointers; checked for null above.
    unsafe {
        if *iid == IUNKNOWN || *iid == ICLASSFACTORY {
            *out = this;
            windows_core::HRESULT(0)
        } else {
            *out = core::ptr::null_mut();
            windows_core::HRESULT(0x80004002_u32 as i32) // E_NOINTERFACE
        }
    }
}
/// The object is a static: it is never freed, whatever the count.
unsafe extern "system" fn refusing_count(_: *mut core::ffi::c_void) -> u32 {
    1
}
unsafe extern "system" fn refusing_create(
    _: *mut core::ffi::c_void,
    _: *mut core::ffi::c_void,
    _: *const windows_core::GUID,
    out: *mut *mut core::ffi::c_void,
) -> windows_core::HRESULT {
    if !out.is_null() {
        // SAFETY: COM's out-pointer, checked for null.
        unsafe { *out = core::ptr::null_mut() };
    }
    REFUSED.fetch_add(1, Ordering::Relaxed);
    windows_core::HRESULT(0x80040111_u32 as i32) // CLASS_E_CLASSNOTAVAILABLE
}
unsafe extern "system" fn refusing_lock(
    _: *mut core::ffi::c_void,
    _: i32,
) -> windows_core::HRESULT {
    windows_core::HRESULT(0)
}

/// How often the shell asked for the extension and did not get it (for the log).
static REFUSED: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// Shell menus alive on this thread, and the registration that keeps the Work Folders
    /// extension out of them (its cookie) while there are any.
    static REFUSALS: std::cell::Cell<(u32, u32)> = const { std::cell::Cell::new((0, 0)) };
}

/// Whether this user has Work Folders set up (its settings or a policy for it are in the
/// registry): then its menu extension is left alone. Read once.
fn work_folders_in_use() -> bool {
    static IN_USE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *IN_USE.get_or_init(|| {
        let found = [
            r"Software\Microsoft\Windows\CurrentVersion\WorkFolders",
            r"Software\Policies\Microsoft\Windows\WorkFolders",
        ]
        .into_iter()
        .find(|key| {
            let path = to_wide(key);
            let mut handle = HKEY::default();
            // SAFETY: the string outlives the call; `handle` is a local out-pointer, closed below.
            unsafe {
                let status = RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(path.as_ptr()),
                    None,
                    ACCESS_MASK(KEY_QUERY_VALUE as u32),
                    &mut handle,
                );
                if status.0 != 0 {
                    return false;
                }
                let _ = RegCloseKey(handle);
            }
            true
        });
        match found {
            Some(key) => tracing::info!(
                key,
                "Work Folders is set up for this user: its menu extension is left alone"
            ),
            None => tracing::info!(
                "Work Folders is not set up: its menu extension stays out of PecoFence's menus (a thread stayed behind per menu)"
            ),
        }
        found.is_some()
    })
}

/// While one lives on a thread, the shell does not get Windows' Work Folders menu extension
/// there (see [`WORK_FOLDERS_MENU`]). Held by every [`ShellContextMenu`] from before its
/// handler is bound until after it is released.
struct WorkFoldersOut(bool);

impl WorkFoldersOut {
    fn new() -> Self {
        windows_core::link!("ole32.dll" "system" fn CoRegisterClassObject(rclsid: *const windows_core::GUID, punk: *mut core::ffi::c_void, dwclscontext: u32, flags: u32, lpdwregister: *mut u32) -> windows_core::HRESULT);
        const CLSCTX_INPROC_SERVER: u32 = 1;
        const REGCLS_MULTIPLEUSE: u32 = 1;
        if work_folders_in_use() {
            return Self(false);
        }
        let (count, mut cookie) = REFUSALS.with(|r| r.get());
        if count == 0 {
            // SAFETY: the class object is a static; COM is initialized on a thread that
            // builds shell menus.
            let hr = unsafe {
                CoRegisterClassObject(
                    &WORK_FOLDERS_MENU,
                    &REFUSING_FACTORY as *const RefusingFactory as *mut core::ffi::c_void,
                    CLSCTX_INPROC_SERVER,
                    REGCLS_MULTIPLEUSE,
                    &mut cookie,
                )
            };
            if hr.is_err() {
                tracing::warn!(error = %Error::from_hresult(hr), "the Work Folders menu extension could not be kept out");
                return Self(false);
            }
        }
        REFUSALS.with(|r| r.set((count + 1, cookie)));
        Self(true)
    }
}

impl Drop for WorkFoldersOut {
    fn drop(&mut self) {
        windows_core::link!("ole32.dll" "system" fn CoRevokeClassObject(dwregister: u32) -> windows_core::HRESULT);
        if !self.0 {
            return;
        }
        let (count, cookie) = REFUSALS.with(|r| r.get());
        if count <= 1 {
            // SAFETY: the cookie of this thread's registration.
            unsafe {
                let _ = CoRevokeClassObject(cookie);
            }
            REFUSALS.with(|r| r.set((0, 0)));
            tracing::debug!(
                refused = REFUSED.load(Ordering::Relaxed),
                "shell menu gone: times the Work Folders menu extension was asked for and kept out so far"
            );
        } else {
            REFUSALS.with(|r| r.set((count - 1, cookie)));
        }
    }
}

/// Held by a test for as long as it has Windows build a menu, taken before the test's COM
/// guard so that it is let go after it: one test thread at a time loads, uses and unloads the
/// menu extensions of the installed programs. The test harness runs several tests at once,
/// each on a thread and in a COM apartment of its own, and an apartment that ends unloads
/// the extensions it loaded, so the next menu loads them afresh. TortoiseSVN's extension,
/// which GitHub's Windows runners have, cannot take two threads asking for its menu object at
/// once right after its DLLs were loaded: its `DllGetClassObject` starts APR with
/// `apr_initialize`, which lets a second thread through before the first has made APR's
/// global pool, and that thread reads through the null pool (CI of PR #299, 2026-12-05: the
/// test program ended with 0xc0000005 while `binds_and_populates_for_a_file` and
/// `a_namespace_shortcut_is_offered_only_with_the_runas_verb` ran side by side; reproduced on
/// Windows Server 2022 with TortoiseSVN 1.15.0). The program's own calls take turns too
/// (`HandlerTurn`); this one also covers the end of the test's thread, where its apartment
/// unloads the extensions, which the program's threads that build menus do not do: the UI
/// thread's apartment lasts, and the start's worker pins what it loaded (`prewarm`).
#[cfg(test)]
pub(crate) fn one_shell_menu_test_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Many items of one folder get the id lists their full paths give (menus-08).
    #[test]
    fn items_found_by_name_have_the_id_lists_of_their_full_paths() {
        windows_core::link!("shell32.dll" "system" fn ILIsEqual(pidl1: *const ITEMIDLIST, pidl2: *const ITEMIDLIST) -> windows_core::BOOL);
        let _sta = crate::com::OleGuard::init();
        let dir = std::env::temp_dir().join(format!("pf-id-lists-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<std::path::PathBuf> = (0..20)
            .map(|i| {
                let p = dir.join(format!("文件 {i} & more.txt"));
                std::fs::write(&p, b"x").unwrap();
                p
            })
            .collect();
        let paths: Vec<&Path> = files.iter().map(|p| p.as_path()).collect();
        let by_name = folder_children(&paths).expect("found by name");
        assert_eq!(by_name.len(), paths.len());
        for (p, pidl) in paths.iter().zip(&by_name) {
            let w = to_wide(&p.to_string_lossy());
            let mut full: LPITEMIDLIST = std::ptr::null_mut();
            // SAFETY: the string outlives the call; both id lists are freed below.
            unsafe {
                let hr = SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut full, SFGAOF(0), None);
                assert!(hr.is_ok() && !full.is_null());
                assert!(ILIsEqual(*pidl, full).as_bool(), "{}", p.display());
                ILFree(Some(full));
                ILFree(Some(*pidl));
            }
        }
        // A name that is not there: nothing, so the caller goes the old way.
        let missing = dir.join("not there.txt");
        let mut with_missing = paths.clone();
        with_missing.push(missing.as_path());
        assert!(folder_children(&with_missing).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The turn: a second thread waits until the first lets go, and the thread that has it
    /// takes it again without waiting and without giving it away when the inner one ends.
    #[test]
    fn one_thread_at_a_time_has_the_turn_and_takes_it_again_itself() {
        let outer = HandlerTurn::take("test");
        assert!(outer.0, "a free turn (or one waited for) is this thread's");
        // SAFETY: plain FFI call.
        let me = unsafe { GetCurrentThreadId() };
        assert_eq!(HANDLER_TURN.load(Ordering::Acquire), me);
        {
            let inner = HandlerTurn::take("test");
            assert!(!inner.0, "taken again by its holder: not a second owner");
        }
        assert_eq!(
            HANDLER_TURN.load(Ordering::Acquire),
            me,
            "the inner one gave nothing away"
        );
        let (about_to_wait, waiting) = std::sync::mpsc::channel();
        let other = std::thread::spawn(move || {
            let started = Instant::now();
            about_to_wait.send(()).unwrap();
            let turn = HandlerTurn::take("test");
            (turn.0, started.elapsed())
        });
        waiting.recv().unwrap();
        std::thread::sleep(Duration::from_millis(80));
        drop(outer);
        let (owned, waited) = other.join().unwrap();
        assert!(owned, "the waiting thread got the turn");
        assert!(
            waited >= Duration::from_millis(60),
            "it waited for the holder: {waited:?}"
        );
        assert!(
            waited < TURN_WAIT,
            "and not for the longest wait: {waited:?}"
        );
    }

    /// Binds Explorer's menu for a real file and merges it into a fresh popup menu.
    #[test]
    fn binds_and_populates_for_a_file() {
        let _turn = one_shell_menu_test_at_a_time();
        let _com = crate::com::OleGuard::init().expect("COM");
        let dir = std::env::temp_dir().join("pecofence-shell-menu-test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("probe.txt");
        std::fs::write(&file, b"x").unwrap();

        let mut menu = ShellContextMenu::for_paths(&[file.as_path()]).expect("IContextMenu");
        // SAFETY: plain FFI; the menu is destroyed below.
        let hmenu = unsafe { CreatePopupMenu() };
        let count = menu
            .populate(hmenu, 0, 0x1000, 0x6FFF, false)
            .expect("QueryContextMenu");
        assert!(count > 0, "shell menu should contribute items");
        assert!(menu.contains(0x1000));
        assert!(!menu.contains(0x1000 + count));
        // At least one of the items carries a canonical verb (open / delete / properties …).
        let verbs: Vec<String> = (0..count).filter_map(|i| menu.verb(0x1000 + i)).collect();
        assert!(verbs.iter().any(|v| !v.is_empty()), "no verbs: {verbs:?}");
        // While populated, menu messages are accepted (WM_INITMENUPOPUP on an unknown submenu is
        // simply ignored by the shell, but must not panic).
        let _ = forward_menu_message(WM_INITMENUPOPUP as u32, hmenu.0 as usize, 0);
        drop(menu);
        assert!(forward_menu_message(WM_INITMENUPOPUP as u32, 0, 0).is_none());
        // SAFETY: we own the menu.
        let _ = unsafe { DestroyMenu(hmenu) };
        let _ = std::fs::remove_dir_all(&dir);
    }
}
