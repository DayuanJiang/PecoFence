//! Explorer's own context menu (`IContextMenu`) for one or more file-system items, merged into a
//! popup menu we own (plan §10.3 task 16: 发送到 / 复制 / 删除 / 固定 … come from the shell).
//!
//! Only the shell helper (`pecofence-shell.exe`) builds such a menu: it reads the rows out of a
//! menu handle that is never shown ([`MenuData`]) and hands them to PecoFence as data. A
//! submenu that fills when it opens gets its `WM_INITMENUPOPUP` from [`MenuData::expand`].

use crate::bindings::*;
use crate::wide::to_wide;
use pecofence_ipc::shell::{Entry, Picture, Sub};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows_core::{Error, Interface, PCSTR, PCWSTR, PWSTR, Result};

/// `GCS_VERBW`: ask `GetCommandString` for the canonical verb as UTF-16.
const GCS_VERBW: u32 = 0x0004;
/// `CMF_OPTIMIZEFORINVOKE`: the menu is not shown, a verb is invoked by name right after.
const CMF_OPTIMIZEFORINVOKE: u32 = 0x0800;
/// `CMF_ASYNCVERBSTATE`: File Explorer builds the classic menu of an icon with it. Windows
/// then asks a packaged app's command for its state without leave to be slow: one that fails
/// has no row (Bandizip's packaged entry, made for the Windows 11 menu); one that answers
/// E_PENDING gets a grey row and is asked again with leave once the menu is up.
const CMF_ASYNCVERBSTATE: u32 = 0x0400;

/// Where `prepare_handler_cache` is: not started, running, or done (whatever its outcome).
static CACHE_STATE: AtomicU8 = AtomicU8::new(CACHE_NOT_STARTED);
const CACHE_NOT_STARTED: u8 = 0;
const CACHE_RUNNING: u8 = 1;
const CACHE_DONE: u8 = 2;
/// A menu built while `prepare_handler_cache` still runs waits this long for it at most.
const CACHE_WAIT: Duration = Duration::from_secs(2);
/// `prepare_handler_cache` got the cache started (its library icon came back).
static CACHE_READY: AtomicBool = AtomicBool::new(false);

/// The thread on which [`prewarm_now`] is building its menu, 0 when none is.
static PREWARM_THREAD: AtomicU32 = AtomicU32::new(0);

/// Whether the calling thread is in the middle of [`prewarm_now`]'s menu: a crash here is a
/// crash while Windows' menu for a file was built, as at a right-click (crashlog's line
/// says `command=Prewarm`).
pub(crate) fn prewarming_here() -> bool {
    // SAFETY: plain FFI call.
    PREWARM_THREAD.load(Ordering::Relaxed) == unsafe { GetCurrentThreadId() }
}

/// What the menu's site was asked for since the last [`take_site_asks`], each with the modules
/// that asked and how often: `window by shell32.dll < shellext.dll`, `service {GUID} as {GUID}
/// by windows.storage.dll < shell32.dll`.
static SITE_ASKS: std::sync::Mutex<Vec<(String, u32)>> = std::sync::Mutex::new(Vec::new());

/// What Windows' menu code and the menu extensions asked the menu's site for since the last
/// call, for the log of a build: the window, and the services File Explorer's view would
/// answer (the shell browser, the folder view), which this site has none of.
pub fn take_site_asks() -> Vec<(String, u32)> {
    SITE_ASKS
        .lock()
        .map(|mut asks| std::mem::take(&mut *asks))
        .unwrap_or_default()
}

/// Notes one ask of the site with the modules that called in, nearest first, three at most
/// (`shell32.dll < shellext.dll < shell32.dll`: Defender's extension, which Windows' menu code
/// asked for its rows), this program's own frames left out.
fn note_site_ask(what: String) {
    let mut frames = [core::ptr::null_mut::<core::ffi::c_void>(); 24];
    // SAFETY: the buffer holds as many frames as are asked for.
    let n = unsafe { RtlCaptureStackBackTrace(1, frames.len() as u32, frames.as_mut_ptr(), None) };
    let ours = crate::crashlog::module_path(None);
    let mut by: Vec<String> = Vec::new();
    for frame in &frames[..n as usize] {
        let Some(module) = crate::crashlog::module_holding(*frame as usize as u64) else {
            continue;
        };
        let path = crate::crashlog::module_path(Some(module));
        let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
        // Windows' libraries of small helpers (`IUnknown_GetWindow`, `IUnknown_QueryService`)
        // ask on behalf of their callers: they are left out too.
        let helper = ["shcore.dll", "shlwapi.dll", "kernel32.dll", "ntdll.dll"]
            .contains(&file.to_ascii_lowercase().as_str());
        if path == ours || helper || by.last().is_some_and(|last| last == file) {
            continue;
        }
        by.push(file.to_string());
        if by.len() == 3 {
            break;
        }
    }
    let ask = format!("{what} by {}", by.join(" < "));
    if let Ok(mut asks) = SITE_ASKS.lock() {
        match asks.iter_mut().find(|(a, _)| *a == ask) {
            Some((_, count)) => *count += 1,
            None => asks.push((ask, 1)),
        }
    }
}

/// The site Windows' menu object gets, as File Explorer's view is the site of its own menus:
/// it names the window the menu is for. Microsoft Defender's extension (shellext.dll) asks its
/// site for a window, then the thread for its active window, and adds no row when neither has
/// one: it loads its icon for that window's scale. In pecofence.exe the fence that was
/// right-clicked was the thread's active window; a thread of the shell helper never has one,
/// and 「使用 Microsoft Defender 扫描...」 was missing from the icon menu.
/// Asked for a service (`IServiceProvider`), it has none, as a menu object without a site
/// has none: the ask is written down ([`take_site_asks`]).
struct MenuSite(isize);

windows_core::implement_decl! {
    impl MenuSite as MenuSite_Impl: [IOleWindow, IServiceProvider]
}

impl IOleWindow_Impl for MenuSite_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        note_site_ask("window".to_string());
        Ok(HWND(self.0 as *mut core::ffi::c_void))
    }
    fn ContextSensitiveHelp(&self, _: windows_core::BOOL) -> Result<()> {
        // E_NOTIMPL.
        Err(Error::from_hresult(windows_core::HRESULT(
            0x80004001_u32 as i32,
        )))
    }
}

impl IServiceProvider_Impl for MenuSite_Impl {
    fn QueryService(
        &self,
        service: *const windows_core::GUID,
        iid: *const windows_core::GUID,
        out: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        // SAFETY: the caller's two identifiers and its out pointer, each read or written only
        // when it is there.
        unsafe {
            if !out.is_null() {
                *out = core::ptr::null_mut();
            }
            if !service.is_null() && !iid.is_null() {
                note_site_ask(format!("service {:?} as {:?}", *service, *iid));
            }
        }
        // E_NOINTERFACE.
        Err(Error::from_hresult(windows_core::HRESULT(
            0x80004002_u32 as i32,
        )))
    }
}

windows_core::link!("shlwapi.dll" "system" fn IUnknown_SetSite(object: *mut core::ffi::c_void, site: *mut core::ffi::c_void) -> windows_core::HRESULT);

/// The shell's context menu object for a set of items plus the command-id range it was given.
pub struct ShellContextMenu {
    menu: IContextMenu,
    first: u32,
    end: u32,
    /// The menu object has a [`MenuSite`]: taken away again before the object is let go.
    sited: bool,
    /// Dropped after `menu`: the Work Folders extension stays out until the handler is gone.
    _work_folders_out: WorkFoldersOut,
}

impl Drop for ShellContextMenu {
    fn drop(&mut self) {
        if self.sited {
            // SAFETY: a live COM object; the site goes, as Explorer takes its own away, so
            // that no extension keeps it past the menu.
            let _ = unsafe { IUnknown_SetSite(self.menu.as_raw(), core::ptr::null_mut()) };
        }
    }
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
            sited: false,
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
        // SAFETY: the array copies the id list; BHID_SFUIObject yields its UI object.
        let menu = unsafe {
            let array: IShellItemArray = SHCreateShellItemArrayFromIDLists(&pidls)?;
            array.BindToHandler(None, &BHID_SFUIObject)
        };
        Ok(Self {
            menu: menu?,
            first: 0,
            end: 0,
            sited: false,
            _work_folders_out: work_folders_out,
        })
    }

    /// Gives the menu object a site that names `window` ([`MenuSite`]), before the menu is
    /// filled: Windows hands the site to each extension it asks for rows.
    pub fn set_site(&mut self, window: HWND) {
        let site: IOleWindow = MenuSite(window.0 as isize).into();
        // SAFETY: two live COM objects; the menu object takes its own reference to the site.
        let hr = unsafe { IUnknown_SetSite(self.menu.as_raw(), site.as_raw()) };
        self.sited = hr.is_ok();
        if hr.is_err() {
            tracing::warn!(
                hresult = hr.0,
                "shell menu: Windows' menu object took no site; an extension that asks for the menu's window gets none"
            );
        }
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
            // SAFETY: hmenu is the menu created above.
            let hr = unsafe {
                self.menu
                    .QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_OPTIMIZEFORINVOKE)
            };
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
        // SAFETY: hmenu is a valid menu owned by the caller.
        let hr = unsafe { self.menu.QueryContextMenu(hmenu, index, first, last, flags) };
        crate::fpu::restore("QueryContextMenu");
        if hr.is_err() {
            return Err(Error::from_hresult(hr));
        }
        let count = (hr.0 as u32) & 0xFFFF;
        self.first = first;
        self.end = first + count;
        Ok(count)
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
            // SAFETY: hmenu is the menu created above.
            let hr = unsafe {
                self.menu
                    .QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_OPTIMIZEFORINVOKE)
            };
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

/// Builds Windows' menu for `paths` once on the calling thread, unseen: the first item menu
/// after a start loads every menu extension of the installed programs, which took 0.5 to 0.9 s
/// on a PC with many of them (the later menus 60 to 180 ms), and that loading is done here
/// instead. For the shell helper, on the thread that builds its menus: what is loaded stays in
/// that thread's apartment, which lasts as long as the process. The caller keeps the menu: the
/// processes that Windows starts for some programs' entries (dllhost.exe, one after the other,
/// 55 to 90 ms each) end 5 s after it is let go, and the first right-click would start them
/// all again (1.1 s with ten of them, 0.2 s while they run). Only
/// once `prepare_handler_cache` got the handler cache started (`Ok(None)` otherwise). The
/// caller chooses `paths`: PecoFence sends one file and never a folder, whose menu runs
/// Windows' 「包含到库中」 helper, where the 0.2.4 freeze started (see there), and one file and
/// no more, since a kind's own handlers would run without the user having touched a file of
/// that kind (AutoCAD's property handler for its drawings, feedback #269).
pub fn prewarm_now(paths: &[&Path], window: Option<HWND>) -> Result<Option<MenuData>> {
    wait_for_handler_cache();
    if !CACHE_READY.load(Ordering::Acquire) {
        tracing::info!("shell menu not prewarmed: the handler cache is not prepared");
        return Ok(None);
    }
    // SAFETY: plain FFI call.
    PREWARM_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
    // Ids as the item menu hands out.
    let built = MenuData::build(paths, 0x1000, 0x6FFF, false, window);
    PREWARM_THREAD.store(0, Ordering::Relaxed);
    built.map(Some)
}

/// Says in the log which modules of other programs an operation brought into this process:
/// `shell extension loaded module=RarExt64.dll by=ItemMenu`, once per module per run. Made
/// before the operation (an item menu, a launch, a cut or copy), it reports when dropped.
/// Every feedback log then tells which extensions that PC has and what loads them.
pub struct LoadWatch {
    by: &'static str,
    before: Vec<HMODULE>,
    /// [`names`](Self::names) handed the modules out: `drop` logs nothing.
    told: bool,
}

impl LoadWatch {
    pub fn new(by: &'static str) -> Self {
        Self {
            by,
            before: loaded_modules(),
            told: false,
        }
    }

    /// The file names of the other programs' modules loaded since this watch was made, every
    /// one of them (the log line comes once per module and run). The shell helper sends them
    /// to PecoFence, which writes the lines with `in=helper`; this watch then logs nothing.
    pub fn names(mut self) -> Vec<String> {
        self.told = true;
        others_loaded_since(&self.before)
    }
}

impl Drop for LoadWatch {
    fn drop(&mut self) {
        static LOGGED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        if self.told {
            return;
        }
        let by = self.by;
        for file in others_loaded_since(&self.before) {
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

/// The file names of the modules of other programs that are loaded now and are not in
/// `before`.
fn others_loaded_since(before: &[HMODULE]) -> Vec<String> {
    let new = loaded_modules().into_iter().filter(|m| !before.contains(m));
    new.filter_map(|module| {
        let path = crate::crashlog::module_path(Some(module));
        let other = !path.is_empty() && crate::crashlog::module_owner(&path) == "other";
        other.then(|| path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string())
    })
    .collect()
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
pub(crate) fn id_lists_for(paths: &[&Path]) -> Vec<LPCITEMIDLIST> {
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

/// Hands a menu message to one menu object; `None` when it did not take it.
fn menu_message(menu: &IContextMenu, msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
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

// ---- Windows' menu as data, for the shell helper

/// Windows' menu for a set of items on a menu handle that is never shown, read out as rows:
/// what the shell helper keeps of its last build. PecoFence shows the rows in a menu of its
/// own, so no other program's menu extension runs in PecoFence.
pub struct MenuData {
    shell: ShellContextMenu,
    hmenu: HMENU,
    /// The submenus seen so far, each with its row's place in the menu above; a [`Sub::id`]
    /// is the place in this list plus 1.
    subs: Vec<(HMENU, u32)>,
    /// The canonical verb of each command id: an extension is asked once per row, however
    /// often the rows are read.
    verbs: std::collections::HashMap<u32, String>,
}

impl MenuData {
    /// Binds Windows' menu for `paths` and fills it with command ids `first..=last`, as an
    /// icon's menu is filled ([`ShellContextMenu::populate`]), then tells the extensions that
    /// the menu opens, as the window of a shown menu does. `window`: the window the menu
    /// object names to its extensions ([`ShellContextMenu::set_site`]).
    pub fn build(
        paths: &[&Path],
        first: u32,
        last: u32,
        extended: bool,
        window: Option<HWND>,
    ) -> Result<Self> {
        let mut shell = ShellContextMenu::for_paths(paths)?;
        if let Some(window) = window {
            shell.set_site(window);
        }
        // SAFETY: a menu of our own, destroyed in `drop`.
        let hmenu = unsafe { CreatePopupMenu() };
        let (subs, verbs) = Default::default();
        let mut data = Self {
            shell,
            hmenu,
            subs,
            verbs,
        };
        data.shell.populate(hmenu, 0, first, last, extended)?;
        let opens = WM_INITMENUPOPUP as u32;
        let _ = menu_message(&data.shell.menu, opens, hmenu.0 as usize, 0);
        Ok(data)
    }

    /// The rows the menu itself (`sub` 0) or one of its submenus has now, the rows of the
    /// submenus below it nested; `None` for a submenu that no read has seen.
    pub fn rows(&mut self, sub: u32) -> Option<Vec<Entry>> {
        let hmenu = match sub {
            0 => self.hmenu,
            n => self.subs.get(n as usize - 1)?.0,
        };
        let (shell, verbs) = (&self.shell, &mut self.verbs);
        let mut verb = |id| {
            let ask = || shell.verb(id).unwrap_or_default();
            (shell.contains(id)).then(|| verbs.entry(id).or_insert_with(ask).clone())
        };
        Some(read_rows(hmenu, &mut self.subs, &mut verb))
    }

    /// The submenu `sub` opens: its extension fills it now (`WM_INITMENUPOPUP`). The rows it
    /// has when the message returns; 发送到 gets its own over the next half second.
    pub fn expand(&mut self, sub: u32) -> Option<Vec<Entry>> {
        let (hmenu, at) = *self.subs.get((sub as usize).checked_sub(1)?)?;
        let opens = WM_INITMENUPOPUP as u32;
        let _ = menu_message(&self.shell.menu, opens, hmenu.0 as usize, at as isize);
        self.rows(sub)
    }

    /// The menu object, to run an entry ([`ShellContextMenu::invoke`]).
    pub fn shell(&self) -> &ShellContextMenu {
        &self.shell
    }
}

impl Drop for MenuData {
    fn drop(&mut self) {
        // SAFETY: the menu made in `build`; the menu object is let go after it, the order in
        // which PecoFence closed a menu and kept its object.
        let _ = unsafe { DestroyMenu(self.hmenu) };
    }
}

/// The rows of `hmenu` as they are now. `subs` numbers the submenus ([`MenuData::subs`]);
/// `verb` gives the canonical verb of a command id, `None` for an id outside the menu's range
/// (such a row goes out with the id 0).
fn read_rows(
    hmenu: HMENU,
    subs: &mut Vec<(HMENU, u32)>,
    verb: &mut dyn FnMut(u32) -> Option<String>,
) -> Vec<Entry> {
    windows_core::link!("user32.dll" "system" fn GetMenuItemInfoW(menu: HMENU, item: u32, by_position: i32, info: *mut MENUITEMINFOW) -> windows_core::BOOL);
    const MIIM_SUBMENU: i32 = 4;
    const MIIM_CHECKMARKS: i32 = 8;
    const MFT_OWNERDRAW: u32 = 0x100;
    const MFT_RADIOCHECK: u32 = 0x200;
    const MFS_GRAYED: u32 = 3;
    // SAFETY: plain FFI call; a handle that is no menu any more counts as empty.
    let count = unsafe { GetMenuItemCount(Some(hmenu)) }.max(0) as u32;
    let mut rows = Vec::with_capacity(count as usize);
    for pos in 0..count {
        let mut text = [0u16; 512];
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: (MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP)
                as u32
                | MIIM_CHECKMARKS as u32,
            dwTypeData: PWSTR(text.as_mut_ptr()),
            cch: text.len() as u32,
            ..Default::default()
        };
        // SAFETY: the text buffer's length is passed; `cch` comes back as the length written.
        if !unsafe { GetMenuItemInfoW(hmenu, pos, 1, &mut info) }.as_bool() {
            continue;
        }
        let verb_of = verb(info.wID);
        let sub = (!info.hSubMenu.0.is_null()).then(|| {
            let known = subs.iter().position(|s| s.0 == info.hSubMenu);
            let at = known.unwrap_or_else(|| {
                subs.push((info.hSubMenu, pos));
                subs.len() - 1
            });
            subs[at].1 = pos;
            Sub {
                id: at as u32 + 1,
                entries: read_rows(info.hSubMenu, subs, verb),
            }
        });
        // An icon the old way (`SetMenuItemBitmaps`) stands where the check mark would.
        let own = |b: HBITMAP| !(-1..=11).contains(&(b.0 as isize));
        let bitmap = if own(info.hbmpItem) {
            info.hbmpItem
        } else {
            info.hbmpUnchecked
        };
        let icon = bitmap_picture(bitmap);
        rows.push(Entry {
            // The picture came from the two check mark fields: Windows draws it in the check
            // mark's place at its own size. Also for a row whose own bitmap is "drawn by a
            // callback" (HBMMENU_CALLBACK, the second 「移动到 OneDrive」): no window asks the
            // extension to draw here, and when PecoFence showed Windows' menu itself the
            // picture of such a row was the one in these fields too.
            mark: icon.is_some() && !own(info.hbmpItem),
            id: if verb_of.is_some() { info.wID } else { 0 },
            text: String::from_utf16_lossy(&text[..(info.cch as usize).min(text.len() - 1)]),
            verb: verb_of.unwrap_or_default(),
            separator: info.fType & MFT_SEPARATOR as u32 != 0,
            grey: info.fState & MFS_GRAYED != 0,
            checked: info.fState & MFS_CHECKED as u32 != 0,
            radio: info.fType & MFT_RADIOCHECK != 0,
            default: info.fState & MFS_DEFAULT as u32 != 0,
            drawn: info.fType & MFT_OWNERDRAW != 0,
            icon,
            sub,
        });
    }
    rows
}

/// The pixels of a menu row's bitmap. `None` for no bitmap, for one that is not the row's own
/// (`HBMMENU_CALLBACK` is -1, Windows' own pictures are 1 to 11) and for one larger than a
/// menu icon is at any scale (64 pixels), so that a menu's line stays far below its limit.
fn bitmap_picture(bitmap: HBITMAP) -> Option<Picture> {
    windows_core::link!("gdi32.dll" "system" fn GetDIBits(hdc: HDC, hbm: HBITMAP, start: u32, lines: u32, bits: *mut core::ffi::c_void, info: *mut BITMAPINFO, usage: u32) -> i32);
    if (-1..=11).contains(&(bitmap.0 as isize)) {
        return None;
    }
    let mut b = BITMAP::default();
    // SAFETY: plain GDI calls; the buffer holds `w * h` pixels of 32 bits, which is what the
    // header asks for, rows from the top; the memory DC made here is deleted.
    unsafe {
        let size = size_of::<BITMAP>() as i32;
        if GetObjectW(HANDLE(bitmap.0), size, Some((&raw mut b).cast())) == 0 {
            return None;
        }
        let (w, h) = (b.bmWidth, b.bmHeight);
        if !(1..=64).contains(&w) || !(1..=64).contains(&h) {
            return None;
        }
        let mut bits = vec![0u8; (w * h * 4) as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        let (dc, to) = (CreateCompatibleDC(None), bits.as_mut_ptr().cast());
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            to,
            &mut info,
            DIB_RGB_COLORS as u32,
        );
        let _ = DeleteDC(dc);
        if lines != h {
            return None;
        }
        // A bitmap without an alpha channel (fewer than 32 bits, or every alpha 0) is opaque.
        if b.bmBitsPixel != 32 || bits.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
            bits.as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|p| p[3] = 255);
        }
        Picture::from_bgra(w as u32, h as u32, &bits)
    }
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
/// Windows Server 2022 with TortoiseSVN 1.15.0; released 0.5.5 ended that way in 20 of 300
/// starts, when a right-click met the menu built in the background). In the programs one
/// thread builds every menu, the main thread of the shell helper, and its apartment lasts as
/// long as its process.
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

    /// The read-out of a menu made by hand: texts, flags, ids inside and outside the range,
    /// a submenu with its number and rows, the pixels of a row's own bitmap, and an icon that
    /// stands in the check mark's place (also beside a bitmap drawn by a callback).
    #[test]
    fn rows_are_read_out_of_a_menu_handle() {
        let pixels: [u8; 16] = [0, 0, 255, 255, 0, 128, 0, 128, 9, 9, 9, 9, 0, 0, 0, 0];
        let state = |state: i32, bitmap: HBITMAP| MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: (MIIM_STATE | MIIM_BITMAP) as u32,
            fState: state as u32,
            hbmpItem: bitmap,
            ..Default::default()
        };
        // SAFETY: menus and a bitmap of our own, destroyed below; the strings are literals.
        let (menu, bitmap) = unsafe {
            let (menu, sub) = (CreatePopupMenu(), CreatePopupMenu());
            let bitmap = CreateBitmap(2, 2, 1, 32, Some(pixels.as_ptr().cast()));
            let (string, popup) = (MF_STRING as u32, MF_POPUP as u32);
            let _ = AppendMenuW(sub, string, 0x1005, windows_core::w!("inner"));
            let _ = AppendMenuW(menu, string, 0x1001, windows_core::w!("&Open\tCtrl+O"));
            let _ = AppendMenuW(menu, MF_SEPARATOR as u32, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, popup, sub.0 as usize, windows_core::w!("发送到"));
            let _ = AppendMenuW(menu, string, 0x9000, windows_core::w!("outside"));
            let _ = SetMenuItemInfoW(menu, 0, true, &state(MFS_DEFAULT | MFS_CHECKED, bitmap));
            let _ = SetMenuItemInfoW(menu, 3, true, &state(MF_GRAYED, HBITMAP(-1isize as _)));
            // An icon set the old way: the two check mark bitmaps, no bitmap of the row's own.
            let _ = AppendMenuW(menu, string, 0x1006, windows_core::w!("old way"));
            let marks = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: 8,
                hbmpChecked: bitmap,
                hbmpUnchecked: bitmap,
                ..Default::default()
            };
            let _ = SetMenuItemInfoW(menu, 4, true, &marks);
            // The same two bitmaps beside a bitmap of the row's own that is "drawn by a
            // callback": the picture is the one of the check mark fields here too.
            let _ = AppendMenuW(menu, string, 0x1007, windows_core::w!("callback"));
            let callback = MENUITEMINFOW {
                fMask: 8 | MIIM_BITMAP as u32,
                hbmpItem: HBITMAP(-1isize as _),
                ..marks
            };
            let _ = SetMenuItemInfoW(menu, 5, true, &callback);
            (menu, bitmap)
        };
        let mut subs = Vec::new();
        let mut verb = |id: u32| (id >> 12 == 1).then(|| format!("verb{id:x}"));
        let rows = read_rows(menu, &mut subs, &mut verb);
        let again = read_rows(menu, &mut subs, &mut verb);
        // SAFETY: made above.
        unsafe {
            let _ = DestroyMenu(menu);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
        }
        assert_eq!(rows, again, "a second read numbers the submenus the same");
        assert_eq!(rows.len(), 6);
        let open = &rows[0];
        assert_eq!((open.id, open.text.as_str()), (0x1001, "&Open\tCtrl+O"));
        assert_eq!(open.verb, "verb1001");
        assert!(open.default && open.checked && !open.grey && !open.separator);
        let icon = open.icon.as_ref().expect("the row's own bitmap");
        assert_eq!((icon.w, icon.h), (2, 2));
        assert_eq!(icon.pixels().unwrap(), pixels);
        assert!(!open.mark, "the row's own bitmap is no check mark");
        let old_way = &rows[4];
        assert!(old_way.mark && old_way.icon.as_ref().is_some_and(|i| i.w == 2));
        let callback = &rows[5];
        assert!(
            callback.mark && callback.icon.as_ref().is_some_and(|i| i.w == 2),
            "a callback row's picture is its check mark bitmap, in the check mark's place"
        );
        assert!(rows[1].separator && rows[1].id == 0 && rows[1].text.is_empty());
        let sub = rows[2].sub.as_ref().expect("a submenu");
        assert_eq!(
            (rows[2].text.as_str(), sub.id, subs.len()),
            ("发送到", 1, 1)
        );
        let inner = &sub.entries[0];
        assert_eq!((inner.id, inner.text.as_str()), (0x1005, "inner"));
        let outside = &rows[3];
        // An id outside the range has no id here; a callback bitmap is no icon.
        assert_eq!((outside.id, outside.verb.as_str()), (0, ""));
        assert!(outside.grey && outside.icon.is_none());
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
        drop(menu);
        // SAFETY: we own the menu.
        let _ = unsafe { DestroyMenu(hmenu) };
        let _ = std::fs::remove_dir_all(&dir);
    }
}
