//! Last-chance crash reporting: an unhandled-exception filter that writes a minidump next to
//! the log and appends the exception code, faulting address and a `module+rva` stack walk to
//! the log itself, so an access violation in a release build can be symbolized afterwards
//! against the build's `.pdb` (`dbghelp SymFromAddr` at `module base + rva`).
//!
//! Rust panics are handled separately by the app's panic hook; this covers what that hook
//! cannot see (AVs in `unsafe` / FFI code, stack overflows, fail-fasts from foreign frames).

use crate::bindings::*;
use crate::wide::to_wide;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use windows_core::PCWSTR;

windows_core::link!("kernel32.dll" "system" fn CreateFileMappingW(file: HANDLE, attributes: *const core::ffi::c_void, protect: u32, size_high: u32, size_low: u32, name: PCWSTR) -> HANDLE);
windows_core::link!("kernel32.dll" "system" fn MapViewOfFile(mapping: HANDLE, access: u32, offset_high: u32, offset_low: u32, bytes: usize) -> *mut core::ffi::c_void);
windows_core::link!("kernel32.dll" "system" fn UnmapViewOfFile(view: *const core::ffi::c_void) -> windows_core::BOOL);

static DUMP_DIR: OnceLock<PathBuf> = OnceLock::new();
static INSTANCE: OnceLock<String> = OnceLock::new();
/// The exit code of a process that was ended because its crash dump did not finish.
pub const DUMP_STUCK: u32 = 0xCFFF_FFFE;
/// A crash dump takes up to two seconds to write. One that is not written this long after it
/// was begun never will be.
pub const DUMP_LIMIT: Duration = Duration::from_secs(15);
/// This process' link to the process that attends it.
static DUMP_LINK: OnceLock<DumpLink> = OnceLock::new();

/// What a crashing process and the process that attends it (`process::attend`) share, by
/// name: two events, set when the dump is begun and when it is written, and a request. A dump
/// written inside the crashing process stops that process' other threads and can then wait
/// for good for a lock one of them holds (the loader's, the heap's; in the shell helper 24 of
/// 400 crashes), and nothing in the process can end it then. So the attendant writes the
/// dump, from outside, where no lock of the crashed process is needed, and it ends a process
/// whose dump does not finish.
pub(crate) struct DumpLink {
    pub begun: HANDLE,
    pub done: HANDLE,
    mapping: HANDLE,
    pub request: *mut DumpRequest,
}
// SAFETY: handles and a view of shared memory, good on every thread of the process.
unsafe impl Send for DumpLink {}
unsafe impl Sync for DumpLink {}

#[repr(C)]
pub(crate) struct DumpRequest {
    /// Set by the attendant: without one the process writes its dump itself.
    pub attended: u32,
    /// The crashing thread and the address of its exception pointers; then the attendant's
    /// answer, and the dump's file (NUL-terminated).
    pub thread: u32,
    pub pointers: u64,
    pub written: u32,
    pub path: [u16; 400],
}

impl DumpLink {
    /// Process `pid`'s link, made or opened. `request` is null when Windows gives no memory.
    pub fn of(pid: u32) -> Self {
        let name = |what: &str| to_wide(&format!("Local\\PecoFence-dump-{what}-{pid}"));
        let size = size_of::<DumpRequest>() as u32;
        let (rw, write) = (0x04, 0x0002);
        // SAFETY: the names are NUL-terminated and outlive the calls; a new mapping is zeroed.
        unsafe {
            let event = |what| CreateEventW(None, true, false, PCWSTR(name(what).as_ptr()));
            let (request, none) = (name("request"), std::ptr::null());
            let request = PCWSTR(request.as_ptr());
            let mapping = CreateFileMappingW(INVALID_HANDLE_VALUE, none, rw, 0, size, request);
            Self {
                begun: event("begun"),
                done: event("done"),
                mapping,
                request: MapViewOfFile(mapping, write, 0, 0, 0).cast(),
            }
        }
    }

    /// The attendant's part: the dump process `pid` asked for, and the word that it is written.
    pub fn write(request: *mut DumpRequest, done: HANDLE, process: HANDLE, pid: u32) {
        // SAFETY: the request is a live view; the process filled it before it set `begun`.
        unsafe {
            let wide = &(*request).path;
            let end = wide.iter().position(|c| *c == 0).unwrap_or(0);
            let path = PathBuf::from(String::from_utf16_lossy(&wide[..end]));
            let (thread, pointers) = ((*request).thread, (*request).pointers);
            // A process that is loading a DLL just then cannot be read whole (about one
            // crash in twenty of the test extension's): a moment later it can.
            for _ in 0..5 {
                if write_dump(process, pid, thread, pointers, true, &path) {
                    (*request).written = 1;
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = SetEvent(done);
        }
    }

    /// The attendant lets go of it.
    pub fn close(self) {
        // SAFETY: closing what `of` opened.
        unsafe {
            let _ = UnmapViewOfFile(self.request.cast());
            let _ = (
                CloseHandle(self.begun),
                CloseHandle(self.done),
                CloseHandle(self.mapping),
            );
        }
    }
}

/// Runs first when a crash is handled, before the dump, which takes up to seconds to write.
pub static FIRST: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
/// Debug builds: the module the crash line names as the faulting one instead of the real one.
#[cfg(debug_assertions)]
static FAKE_MODULE: OnceLock<String> = OnceLock::new();

/// Debug builds: the next crash line names `module` (`ExplorerPatcher.amd64.dll`) as the
/// faulting module, as when another program's DLL crashes inside PecoFence (test scripts'
/// `crash <module>`).
#[cfg(debug_assertions)]
pub fn fake_faulting_module(module: &str) {
    let _ = FAKE_MODULE.set(module.to_string());
}

/// Installs the filter. `dump_dir` receives `crash-<instance>-<ticks>.dmp`; `instance` tags the
/// files of a second (test) instance.
pub fn install(dump_dir: PathBuf, instance: &str) {
    let _ = DUMP_DIR.set(dump_dir);
    let _ = INSTANCE.set(instance.to_string());
    // SAFETY: plain FFI call.
    let _ = DUMP_LINK.set(DumpLink::of(unsafe { GetCurrentProcessId() }));
    // SAFETY: registering a plain extern "system" callback.
    unsafe {
        // The generated wrapper takes `Option<LPTOP_LEVEL_EXCEPTION_FILTER>`, itself an Option.
        SetUnhandledExceptionFilter(Some(Some(
            filter as unsafe extern "system" fn(*const EXCEPTION_POINTERS) -> i32,
        )));
    }
}

/// The loaded module containing `addr`, if any. It stays loaded until the process ends:
/// another thread cannot unload it while the filter reads its version resource.
fn module_at(addr: u64) -> Option<HMODULE> {
    let mut module = HMODULE::default();
    // SAFETY: querying the module containing `addr`; pinning it is harmless in a process that
    // is crashing.
    let found = unsafe {
        GetModuleHandleExW(
            (GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN) as u32,
            PCWSTR(addr as usize as *const u16),
            &mut module,
        )
    };
    (found.as_bool() && !module.0.is_null()).then_some(module)
}

/// The loaded module containing `addr`, if any, for a process that goes on running: the
/// module is not pinned, so it can still be unloaded.
pub(crate) fn module_holding(addr: u64) -> Option<HMODULE> {
    let mut module = HMODULE::default();
    // SAFETY: querying the module containing `addr` without changing its reference count.
    let found = unsafe {
        GetModuleHandleExW(
            (GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT)
                as u32,
            PCWSTR(addr as usize as *const u16),
            &mut module,
        )
    };
    (found.as_bool() && !module.0.is_null()).then_some(module)
}

/// `module+rva` for an address in this process (module = file name only).
fn locate(addr: u64) -> String {
    describe(addr, module_at(addr))
}

/// As [`locate`], without pinning the module (see [`module_holding`]).
pub(crate) fn locate_unpinned(addr: u64) -> String {
    describe(addr, module_holding(addr))
}

fn describe(addr: u64, module: Option<HMODULE>) -> String {
    let Some(module) = module else {
        return format!("{addr:#x}");
    };
    let path = module_path(Some(module));
    let file = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
    format!("{file}+{:#x}", addr.wrapping_sub(module.0 as usize as u64))
}

/// The full path of `module` (`None`: the program itself).
pub(crate) fn module_path(module: Option<HMODULE>) -> String {
    let mut name = [0u16; 260];
    // SAFETY: buffer of the stated length.
    let n = unsafe { GetModuleFileNameW(module, windows_core::PWSTR(name.as_mut_ptr()), 260) };
    String::from_utf16_lossy(&name[..(n as usize).min(name.len())])
}

windows_core::link!("kernel32.dll" "system" fn GetSystemWindowsDirectoryW(buffer: windows_core::PWSTR, size: u32) -> u32);
windows_core::link!("kernel32.dll" "system" fn TerminateProcess(process: HANDLE, code: u32) -> windows_core::BOOL);

/// Who ships the module at `path`: `windows`, `pecofence` (next to the program) or `other`,
/// another program's DLL that loaded into PecoFence (a shell extension, an input method, a
/// hook). The next start names an `other` module in its notice (feedback #97, GitHub #167).
pub(crate) fn module_owner(path: &str) -> &'static str {
    let mut dir = [0u16; 260];
    // SAFETY: buffer of the stated length.
    let n = unsafe { GetSystemWindowsDirectoryW(windows_core::PWSTR(dir.as_mut_ptr()), 260) };
    let windows = String::from_utf16_lossy(&dir[..(n as usize).min(dir.len())]);
    let exe = module_path(None);
    let program = exe.rsplit_once(['\\', '/']).map_or("", |(dir, _)| dir);
    owner_of(path, &windows, program)
}

/// [`module_owner`] for a module path, the Windows folder and the program's folder. The
/// WebView2 Runtime (the settings page) comes with Windows, outside its folder.
fn owner_of(path: &str, windows: &str, program: &str) -> &'static str {
    let path = path.to_lowercase().replace('/', "\\");
    let inside = |dir: &str| {
        let dir = dir.trim_end_matches(['\\', '/']).to_lowercase();
        !dir.is_empty() && path.starts_with(&format!("{dir}\\"))
    };
    if inside(windows) || path.contains("\\microsoft\\edgewebview\\") {
        "windows"
    } else if inside(program) {
        "pecofence"
    } else {
        "other"
    }
}

/// The file version (`32.0.21025.10016`) in the version resource of the module containing
/// `addr`, read from the module's mapped image: no file access, no allocation but the result.
fn module_version(addr: u64) -> Option<String> {
    const VS_VERSION_INFO: usize = 1;
    const VS_FFI_SIGNATURE: u32 = 0xFEEF_04BD;
    let module = module_at(addr)?;
    // SAFETY: the resource lies in the image of a loaded module, and every read stays within
    // the size Windows reports for it.
    unsafe {
        let res = FindResourceW(
            Some(module),
            PCWSTR(VS_VERSION_INFO as *const u16),
            RT_VERSION,
        );
        if res.0.is_null() {
            return None;
        }
        let size = SizeofResource(Some(module), res) as usize;
        let data = LockResource(LoadResource(Some(module), res)) as *const u8;
        if data.is_null() {
            return None;
        }
        // VS_FIXEDFILEINFO follows the VS_VERSIONINFO header and its key, 32-bit aligned.
        let fixed = std::mem::size_of::<VS_FIXEDFILEINFO>();
        let mut at = 0;
        while at + fixed <= size.min(256) {
            let info = std::ptr::read_unaligned(data.add(at).cast::<VS_FIXEDFILEINFO>());
            if info.dwSignature == VS_FFI_SIGNATURE {
                let (ms, ls) = (info.dwFileVersionMS, info.dwFileVersionLS);
                return Some(format!(
                    "{}.{}.{}.{}",
                    ms >> 16,
                    ms & 0xFFFF,
                    ls >> 16,
                    ls & 0xFFFF
                ));
            }
            at += 4;
        }
        None
    }
}

unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
    // Everything here must tolerate a corrupted process: no allocation-heavy work beyond a
    // few strings, no locks we may already hold (tracing's writer is a mutex — accept the
    // small risk; the dump is written first so it survives a hang).
    const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
    const EXCEPTION_ACCESS_VIOLATION: u32 = 0xC000_0005;
    const EXCEPTION_IN_PAGE_ERROR: u32 = 0xC000_0006;
    // SAFETY: the OS hands a valid EXCEPTION_POINTERS to the filter.
    let (code, address, ctx, fault) = unsafe {
        if info.is_null() || (*info).ExceptionRecord.is_null() {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let rec = &*(*info).ExceptionRecord;
        // An access violation also says what the instruction tried and at which address.
        let fault = (matches!(
            rec.ExceptionCode,
            EXCEPTION_ACCESS_VIOLATION | EXCEPTION_IN_PAGE_ERROR
        ) && rec.NumberParameters >= 2)
            .then(|| (rec.ExceptionInformation[0], rec.ExceptionInformation[1]));
        (
            rec.ExceptionCode,
            rec.ExceptionAddress as usize as u64,
            (*info).ContextRecord,
            fault,
        )
    };
    crate::hangwatch::crash_begun();
    if let Some(first) = FIRST.get() {
        first();
    }
    #[cfg(debug_assertions)]
    hold_loader_lock();
    let dump = crash_dump(info);
    let frames = walk(ctx);
    let access = fault.map(|(kind, _)| match kind {
        0 => "read",
        1 => "write",
        8 => "execute",
        _ => "other",
    });
    let accessed = fault.map(|(_, accessed)| format!("{accessed:#x}"));
    // A floating-point exception: the control word of the thread says which ones were unmasked
    // (default 0x1f80, everything masked; see crate::fpu).
    #[cfg(target_arch = "x86_64")]
    let mxcsr = (matches!(code, 0xC000_008D..=0xC000_0093 | 0xC000_02B4 | 0xC000_02B5)
        && !ctx.is_null())
    .then(|| {
        // SAFETY: the context record the OS handed to the filter.
        let value = unsafe { (*ctx).MxCsr };
        format!("{value:#06x}")
    });
    #[cfg(not(target_arch = "x86_64"))]
    let mxcsr: Option<String> = None;
    let at_version = module_version(address);
    // This function is part of pecofence.exe: the build the exe's frames in the stack are from.
    let exe_version = module_version(filter as *const () as usize as u64);
    let at = locate(address);
    let owner = module_at(address).map(|m| module_owner(&module_path(Some(m))));
    // A test's module stands for one at that path; a bare name for another program's.
    #[cfg(debug_assertions)]
    let (at, owner) = match (FAKE_MODULE.get(), at.split_once('+')) {
        (Some(module), Some((_, rva))) => {
            let file = module.rsplit(['\\', '/']).next().unwrap_or(module);
            (format!("{file}+{rva}"), Some(module_owner(module)))
        }
        _ => (at, owner),
    };
    // What the UI thread was doing, when it was running a command (another thread may be the
    // one that crashed).
    let command = crate::hangwatch::running_command();
    // On the thread that builds the item menu in the background, that build is what crashed.
    let command = if crate::shell_menu::prewarming_here() {
        Some("Prewarm".to_string())
    } else {
        command
    };
    tracing::error!(
        code = format_args!("{code:#010x}"),
        at = %at,
        command = command.as_deref(),
        module_version = at_version.as_deref(),
        module_owner = owner,
        access,
        address = accessed.as_deref(),
        mxcsr = mxcsr.as_deref(),
        exe_version = exe_version.as_deref(),
        dump = ?dump,
        stack = %frames.join("\n"),
        "CRASH (unhandled exception)"
    );
    // The process ends when this returns: the line has to be in the file by then.
    pecofence_core::log_file::written(pecofence_core::log_file::EXIT_WAIT);
    // A crash inside another program's module ends the process here, with the exception's code
    // as its exit code: the watchdog reads that code and starts PecoFence again. Returning to
    // Windows instead hands the crash to Windows Error Reporting, and the dead process stayed,
    // with its fences on screen, until that report was done: 1 to 2 s on a test box, about
    // 50 s on a user's PC (GitHub #167). A crash in PecoFence's own code or in a Windows file
    // still goes that way, so Windows records and reports it.
    if owner == Some("other") {
        // SAFETY: plain FFI call on this process.
        unsafe {
            let _ = TerminateProcess(GetCurrentProcess(), code);
        }
    }
    EXCEPTION_CONTINUE_SEARCH
}

/// Debug builds: with `PECOFENCE_TEST_LOADER_LOCK` set, another thread loads and unloads a DLL
/// over and over for two seconds from the moment of the crash (`wlidprov.dll`, which
/// Windows' menu code was seen loading when a helper's dump hung), so that it is inside the
/// loader, with the loader's lock, most of that time (test scripts): the state in which a
/// dump written inside the process waits for good, when its writer stops that thread there.
#[cfg(debug_assertions)]
fn hold_loader_lock() {
    use std::sync::atomic::{AtomicBool, Ordering};
    windows_core::link!("kernel32.dll" "system" fn FreeLibrary(module: HMODULE) -> windows_core::BOOL);
    static LOADING: AtomicBool = AtomicBool::new(false);
    if std::env::var_os("PECOFENCE_TEST_LOADER_LOCK").is_none() {
        return;
    }
    std::thread::spawn(|| {
        let name = to_wide("wlidprov.dll");
        let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < until {
            // SAFETY: plain FFI calls; the name is NUL-terminated and outlives them.
            unsafe {
                let module = LoadLibraryExW(PCWSTR(name.as_ptr()), None, 0);
                LOADING.store(true, Ordering::Release);
                if !module.0.is_null() {
                    let _ = FreeLibrary(module);
                }
            }
        }
    });
    while !LOADING.load(Ordering::Acquire) {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// The dump of this crash: asked of the attendant when there is one, written here otherwise.
fn crash_dump(info: *const EXCEPTION_POINTERS) -> Option<PathBuf> {
    let dir = DUMP_DIR.get()?;
    let instance = INSTANCE.get().map(String::as_str).unwrap_or("main");
    // SAFETY: plain FFI calls; the link is this process' own and is never closed; the
    // exception pointers come from the filter's own argument.
    unsafe {
        let path = dir.join(format!("crash-{instance}-{}.dmp", GetTickCount64()));
        let (process, pid, thread) = (
            GetCurrentProcess(),
            GetCurrentProcessId(),
            GetCurrentThreadId(),
        );
        let Some(link) = DUMP_LINK.get() else {
            return write_dump(process, pid, thread, info as u64, false, &path).then_some(path);
        };
        // Debug builds: with `PECOFENCE_TEST_DUMP_STUCK` the dump is written here and never
        // returns, as when its writer waits for a lock (test scripts).
        let stuck =
            cfg!(debug_assertions) && std::env::var_os("PECOFENCE_TEST_DUMP_STUCK").is_some();
        let (request, wide) = (link.request, to_wide(&path.to_string_lossy()));
        let asked = !stuck
            && !request.is_null()
            && (*request).attended != 0
            && wide.len() <= (*request).path.len();
        if asked {
            (&mut (*request).path)[..wide.len()].copy_from_slice(&wide);
            ((*request).pointers, (*request).thread) = (info as u64, thread);
        }
        let _ = SetEvent(link.begun);
        if stuck {
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        let written = if asked {
            // The attendant ends this process at its limit: a little longer, then on
            // without a dump.
            let _ = WaitForSingleObject(link.done, DUMP_LIMIT.as_millis() as u32 + 5000);
            (*request).written != 0
        } else {
            let written = write_dump(process, pid, thread, info as u64, false, &path);
            let _ = SetEvent(link.done);
            written
        };
        written.then_some(path)
    }
}

/// Writes the dump of the crash of process `pid`'s thread `thread` to `path`. `pointers`: the
/// address of the exception pointers in that process; `outside`: it is not this process.
fn write_dump(
    process: HANDLE,
    pid: u32,
    thread: u32,
    pointers: u64,
    outside: bool,
    path: &Path,
) -> bool {
    // dbghelp is for one thread at a time, and this process may attend several.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: plain FFI calls with valid handles / buffers.
    unsafe {
        let wide = to_wide(&path.to_string_lossy());
        let file = CreateFileW(
            PCWSTR(wide.as_ptr()),
            GENERIC_WRITE as u32,
            0,
            None,
            CREATE_ALWAYS as u32,
            FILE_ATTRIBUTE_NORMAL as u32,
            None,
        );
        if file.0.is_null() || file.0 as isize == -1 {
            return false;
        }
        let exception = MINIDUMP_EXCEPTION_INFORMATION {
            ThreadId: thread,
            ExceptionPointers: pointers as *mut EXCEPTION_POINTERS,
            ClientPointers: windows_core::BOOL(outside.into()),
        };
        let ok = MiniDumpWriteDump(
            process,
            pid,
            file,
            MiniDumpWithIndirectlyReferencedMemory
                | MiniDumpScanMemory
                | MiniDumpWithThreadInfo
                | MiniDumpWithDataSegs,
            Some(&exception),
            None,
            None,
        );
        if !ok.as_bool() {
            let error = GetLastError();
            tracing::warn!(
                pid,
                outside,
                error = format_args!("{error:#010x}"),
                "crash dump not written"
            );
        }
        let _ = CloseHandle(file);
        ok.as_bool()
    }
}

unsafe extern "system" fn function_table_access(h: HANDLE, addr: u64) -> *mut core::ffi::c_void {
    // SAFETY: forwards to dbghelp with the caller's arguments.
    unsafe { SymFunctionTableAccess64(h, addr) }
}

unsafe extern "system" fn module_base(h: HANDLE, addr: u64) -> u64 {
    // SAFETY: forwards to dbghelp with the caller's arguments.
    unsafe { SymGetModuleBase64(h, addr) }
}

/// Frames of the faulting thread as `module+rva`, from the exception context (the filter's own
/// frames are not part of it).
fn walk(ctx: *mut CONTEXT) -> Vec<String> {
    let mut out = Vec::new();
    if ctx.is_null() {
        return out;
    }
    // SAFETY: dbghelp stack walk over a copy of the faulting context; all pointers are to
    // locals or to the context the OS passed in.
    unsafe {
        let process = GetCurrentProcess();
        let _ = SymInitializeW(process, PCWSTR::null(), true);
        let mut context: CONTEXT = *ctx;
        let mut frame = STACKFRAME64::default();
        #[cfg(target_arch = "x86_64")]
        {
            frame.AddrPC.Offset = context.Rip;
            frame.AddrFrame.Offset = context.Rbp;
            frame.AddrStack.Offset = context.Rsp;
        }
        #[cfg(target_arch = "aarch64")]
        {
            frame.AddrPC.Offset = context.Pc;
            frame.AddrFrame.Offset = context.Anonymous.Anonymous.Fp;
            frame.AddrStack.Offset = context.Sp;
        }
        frame.AddrPC.Mode = AddrModeFlat;
        frame.AddrFrame.Mode = AddrModeFlat;
        frame.AddrStack.Mode = AddrModeFlat;
        for _ in 0..48 {
            #[cfg(target_arch = "x86_64")]
            let machine = IMAGE_FILE_MACHINE_AMD64 as u32;
            #[cfg(target_arch = "aarch64")]
            let machine = 0xAA64u32; // IMAGE_FILE_MACHINE_ARM64
            let ok = StackWalk64(
                machine,
                process,
                GetCurrentThread(),
                &mut frame,
                (&mut context as *mut CONTEXT).cast(),
                None,
                Some(function_table_access),
                Some(module_base),
                None,
            );
            if !ok.as_bool() || frame.AddrPC.Offset == 0 {
                break;
            }
            out.push(format!("  {}", locate(frame.AddrPC.Offset)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::owner_of;

    #[test]
    fn faulting_modules_are_told_apart_by_folder() {
        let (windows, program) = (r"C:\WINDOWS", r"C:\Program Files\PecoFence");
        let owner = |path| owner_of(path, windows, program);
        assert_eq!(owner(r"C:\Windows\System32\combase.dll"), "windows");
        // The GPU driver's DLLs are in the driver store, inside the Windows folder.
        assert_eq!(
            owner(r"C:\WINDOWS\System32\DriverStore\FileRepository\u0.inf_amd64\B1\amdxx64.dll"),
            "windows"
        );
        assert_eq!(
            owner(
                r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\142.0\EBWebView\x64\EmbeddedBrowserWebView.dll"
            ),
            "windows"
        );
        assert_eq!(
            owner(r"C:\Program Files\PecoFence\pecofence.exe"),
            "pecofence"
        );
        assert_eq!(
            owner(r"C:\Program Files\PecoFence\WebView2Loader.dll"),
            "pecofence"
        );
        assert_eq!(
            owner(
                r"C:\Users\a\AppData\Local\Kingsoft\WPS Office\12.1.0.29162\office6\qingshellext64.dll"
            ),
            "other"
        );
        assert_eq!(
            owner(r"C:\Program Files\ExplorerPatcher\ExplorerPatcher.amd64.dll"),
            "other"
        );
        // A folder whose name only starts like the program's is another one.
        assert_eq!(owner(r"C:\Program Files\PecoFence2\x.dll"), "other");
        assert_eq!(owner(r"C:\Windows.old\System32\x.dll"), "other");
        // A bare name (a test's module) is in neither folder.
        assert_eq!(owner("qingshellext64.dll"), "other");
        assert_eq!(owner_of("x.dll", "", ""), "other");
    }
}
