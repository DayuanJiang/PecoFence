//! Process helpers: spawn a detached helper, wait for a process to exit.

use crate::bindings::*;
use crate::wide::to_wide;
use windows_core::{Error, PCWSTR, PWSTR, Result};

const SYNCHRONIZE: u32 = 0x0010_0000;

windows_core::link!("kernel32.dll" "system" fn GetProcessTimes(process: HANDLE, created: *mut u64, exited: *mut u64, kernel: *mut u64, user: *mut u64) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn TerminateProcess(process: HANDLE, code: u32) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn GetProcessIoCounters(process: HANDLE, counters: *mut IoCounters) -> windows_core::BOOL);
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

/// Windows' IO_COUNTERS: reads, writes and other operations, then the bytes of each.
#[repr(C)]
#[derive(Default)]
struct IoCounters {
    operations: [u64; 3],
    bytes: [u64; 3],
}

/// Attends the process with `pid` until it has ended: returns its exit code, how long it ran,
/// whether it was ended here and when it ended (milliseconds of the Unix clock). `None` at
/// once if it cannot be opened. When the process crashes, its dump is written here, from
/// outside (`crashlog::DumpLink`), on a thread of its own; a process whose dump was begun and
/// is not written `crashlog::DUMP_LIMIT` later, whoever writes it, is ended here with the exit
/// code `crashlog::DUMP_STUCK`.
pub fn attend(pid: u32) -> Option<(u32, std::time::Duration, bool, u64)> {
    use crate::crashlog::{DUMP_LIMIT, DUMP_STUCK, DumpLink};
    // To wait for it, to end it, and to read it for its dump.
    const ACCESS: u32 = SYNCHRONIZE | 0x0001 | 0x0010 | 0x0040 | 0x0400;
    const SECOND: u32 = WAIT_OBJECT_0 as u32 + 1;
    let (mut code, mut created, mut exited, mut unused) = (0u32, 0u64, 0u64, 0u64);
    // SAFETY: plain FFI calls; FILETIMEs are written as u64 (same layout); the handles are
    // closed afterwards; the link's request is a live view until `close`.
    unsafe {
        let h = OpenProcess(ACCESS, false, pid);
        if h.0.is_null() {
            return None;
        }
        let link = DumpLink::of(pid);
        if !link.request.is_null() {
            (*link.request).attended = 1;
        }
        let (mut stuck, mut writer) = (false, None);
        // Its end; or its dump begun, and then its end or the dump written, in time.
        if WaitForMultipleObjects(&[h, link.begun], false, INFINITE) == SECOND {
            if !link.request.is_null() && (*link.request).thread != 0 {
                let (request, done, process) =
                    (link.request as usize, link.done.0 as usize, h.0 as usize);
                writer = Some(std::thread::spawn(move || {
                    DumpLink::write(request as _, HANDLE(done as _), HANDLE(process as _), pid)
                }));
            }
            let limit = DUMP_LIMIT.as_millis() as u32;
            stuck = WaitForMultipleObjects(&[h, link.done], false, limit) == WAIT_TIMEOUT as u32
                && TerminateProcess(h, DUMP_STUCK).as_bool();
        }
        let _ = WaitForSingleObject(h, INFINITE);
        // A writer that did not finish goes on using the link: it keeps it.
        if !(stuck && writer.is_some()) {
            let _ = writer.map(|w| w.join());
            link.close();
        }
        let ok = GetExitCodeProcess(h, &mut code).as_bool()
            && GetProcessTimes(h, &mut created, &mut exited, &mut unused, &mut unused).as_bool();
        let _ = CloseHandle(h);
        // FILETIME counts 100 ns intervals.
        let ran = std::time::Duration::from_nanos(exited.saturating_sub(created) * 100);
        ok.then_some((code, ran, stuck, unix_ms(exited)))
    }
}

/// A FILETIME (100 ns intervals since 1601) as milliseconds of the Unix clock.
fn unix_ms(filetime: u64) -> u64 {
    (filetime / 10_000).saturating_sub(11_644_473_600_000)
}

/// When this process was made (milliseconds of the Unix clock).
pub fn made_unix_ms() -> u64 {
    let (mut created, mut unused) = (0u64, 0u64);
    // SAFETY: FILETIMEs are written as u64 (same layout) into locals; a pseudo handle.
    let _ = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut unused,
            &mut unused,
            &mut unused,
        )
    };
    unix_ms(created)
}

/// The program file a running process was started from.
pub fn image_path(pid: u32) -> Option<std::path::PathBuf> {
    // SAFETY: plain FFI calls; the handle is closed before returning.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if process.0.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(process, 0, windows_core::PWSTR(buf.as_mut_ptr()), &mut len)
                .as_bool();
        let _ = CloseHandle(process);
        ok.then(|| std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// For a helper process whose standard input and output are the pipes of its protocol
/// (`pecofence-shell.exe`): takes the two as files of its own and leaves nothing of them in the
/// process's standard handles. Other programs' code runs in such a helper, and neither a print
/// of theirs nor a program they start may get at the pipes: the handles are no longer inherited,
/// and standard input, output and error are the null device from here on.
///
/// `None` when the process was started without the two pipes.
pub fn private_std_pipes() -> Option<(std::fs::File, std::fs::File)> {
    use std::os::windows::io::{FromRawHandle, IntoRawHandle};
    windows_core::link!("kernel32.dll" "system" fn GetStdHandle(which: u32) -> *mut core::ffi::c_void);
    windows_core::link!("kernel32.dll" "system" fn SetStdHandle(which: u32, handle: *mut core::ffi::c_void) -> windows_core::BOOL);
    windows_core::link!("kernel32.dll" "system" fn SetHandleInformation(handle: *mut core::ffi::c_void, mask: u32, flags: u32) -> windows_core::BOOL);
    const STD_INPUT: u32 = -10i32 as u32;
    const STD_OUTPUT: u32 = -11i32 as u32;
    const STD_ERROR: u32 = -12i32 as u32;
    const HANDLE_FLAG_INHERIT: u32 = 1;
    let usable = |h: *mut core::ffi::c_void| !h.is_null() && h as isize != -1;
    // SAFETY: plain FFI calls. The two handles came with the process and are owned by nothing
    // else: the files returned own them from here. The null device's handles are given to the
    // process for good.
    unsafe {
        let (input, output) = (GetStdHandle(STD_INPUT), GetStdHandle(STD_OUTPUT));
        if !usable(input) || !usable(output) {
            return None;
        }
        let _ = SetHandleInformation(input, HANDLE_FLAG_INHERIT, 0);
        let _ = SetHandleInformation(output, HANDLE_FLAG_INHERIT, 0);
        for which in [STD_INPUT, STD_OUTPUT, STD_ERROR] {
            let null = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open("NUL");
            let _ = SetStdHandle(
                which,
                null.map_or(std::ptr::null_mut(), |f| f.into_raw_handle()),
            );
        }
        Some((
            std::fs::File::from_raw_handle(input),
            std::fs::File::from_raw_handle(output),
        ))
    }
}

/// What became of a call of [`end_other`].
#[derive(Debug, Clone, Copy)]
pub struct Ended {
    /// Windows opened the process for the call (`error` is of the open when it did not).
    pub opened: bool,
    /// Windows took the call: the process ends with the code given.
    pub ended: bool,
    /// Windows' error code when it did not take the call, else 0. 5 (access denied) is also
    /// its answer for a process that is ending already (a helper that ended itself a moment
    /// before, when its input closed); 87: no process of that id is left.
    pub error: u32,
    /// The process was gone when the wait was over.
    pub gone: bool,
    /// Its exit code, when it was gone and Windows said one.
    pub code: Option<u32>,
}

/// Ends process `pid` with exit code `code` and waits up to `wait_ms` for it to be gone
/// (a process is gone when the last of its threads has left: one inside a call of a driver
/// that does not return keeps it).
pub fn end_other(pid: u32, code: u32, wait_ms: u32) -> Ended {
    const PROCESS_TERMINATE: u32 = 0x0001;
    const NO_SUCH_PROCESS: u32 = 87;
    // SAFETY: plain FFI calls; the handle is closed here.
    unsafe {
        let h = OpenProcess(
            PROCESS_TERMINATE | SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        );
        if h.0.is_null() {
            let error = GetLastError();
            return Ended {
                opened: false,
                ended: false,
                error,
                gone: error == NO_SUCH_PROCESS,
                code: None,
            };
        }
        let ended = TerminateProcess(h, code).as_bool();
        let error = if ended { 0 } else { GetLastError() };
        let gone = WaitForSingleObject(h, wait_ms) == 0;
        let mut exit = 0u32;
        let code = (gone && GetExitCodeProcess(h, &mut exit).as_bool()).then_some(exit);
        let _ = CloseHandle(h);
        Ended {
            opened: true,
            ended,
            error,
            gone,
            code,
        }
    }
}

/// How many file and device operations (reads, writes, deletes, folder listings) process `pid`
/// has made so far, as Task Manager counts them. A number that grows says that the process
/// works, also when it shows no window. `None`: no such process, or Windows did not open it.
pub fn io_operations(pid: u32) -> Option<u64> {
    // SAFETY: plain FFI calls; `io` is a live struct and the handle is closed here.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if h.0.is_null() {
            return None;
        }
        let mut io = IoCounters::default();
        let ok = GetProcessIoCounters(h, &mut io).as_bool();
        let _ = CloseHandle(h);
        ok.then_some(io.operations.iter().sum())
    }
}

/// Ends this process at once with `code`, without running anything of the modules loaded in it
/// (`std::process::exit` runs their unload code, which waits for locks a hung thread may hold).
pub fn end_now(code: u32) -> ! {
    // SAFETY: plain FFI call on this process's pseudo handle.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), code);
    }
    std::process::abort()
}

/// How long the calling thread has run so far: its own time on a processor, without the time
/// it waited for one. From Windows' count of the thread's processor cycles and the processor's
/// frequency (the registry's `~MHz`), exact to a fraction of a millisecond; the thread times
/// Windows gives directly (`GetThreadTimes`) go in steps of 15.6 ms. `None` when Windows
/// names no frequency or no count.
pub fn thread_run_time() -> Option<std::time::Duration> {
    static HZ: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    let hz = (*HZ.get_or_init(|| {
        let key = to_wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0");
        let name = to_wide("~MHz");
        let (mut mhz, mut size) = (0u32, 4u32);
        // SAFETY: the out-pointers are locals of the sizes given; the type is held to a DWORD.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
                RRF_RT_REG_DWORD as u32,
                None,
                Some((&raw mut mhz).cast()),
                Some(&mut size),
            )
        };
        let hz = (status.0 == 0 && mhz > 0).then(|| u64::from(mhz) * 1_000_000);
        tracing::info!(
            mhz,
            known = hz.is_some(),
            "thread run time: the processor's frequency"
        );
        hz
    }))?;
    let mut cycles = 0u64;
    // SAFETY: plain FFI call on the calling thread's own pseudo handle.
    let counted = unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles) }.as_bool();
    let nanos = u128::from(cycles) * 1_000_000_000 / u128::from(hz);
    counted.then(|| std::time::Duration::from_nanos(nanos as u64))
}

pub fn current_pid() -> u32 {
    // SAFETY: plain FFI call.
    unsafe { GetCurrentProcessId() }
}

/// Has Windows read every page of the library `name` (one this process has loaded) into
/// memory now, on the calling thread, which should be a worker: the first use of a part of
/// a library since Windows started otherwise reads that part from the disk on the thread
/// that uses it. Returns the bytes asked for; `None` when the library is not loaded or
/// Windows refused.
pub fn read_module_ahead(name: &str) -> Option<usize> {
    windows_core::link!("kernel32.dll" "system" fn FreeLibrary(module: HMODULE) -> windows_core::BOOL);
    let wide = to_wide(name);
    let mut module = HMODULE::default();
    // SAFETY: the library is held (flags 0 count a reference) while its pages are asked for.
    unsafe {
        if !GetModuleHandleExW(0, PCWSTR(wide.as_ptr()), &mut module).as_bool() {
            return None;
        }
        let bytes = read_image_pages(module.0 as *const u8);
        let _ = FreeLibrary(module);
        bytes
    }
}

/// Has Windows read this program's own file into memory, on the calling thread, which should
/// be a worker: every page of the image the program runs from is asked for. A program's code
/// is read from its file a few pages at a time when a piece of it first runs, on the thread
/// that runs it: on the thread of the windows that read is a wait no stack names (the thread
/// stands at the first instruction of a function of its own). Measured with the kernel's
/// page fault trace on test boxes: the first one-minute check took 4 to 9 such reads of
/// pecofence.exe, 112 to 190 ms in all, in 6 of 10 runs; 106 reads and 1,054 ms after memory
/// that was not in use had been taken away. The thread reads in Windows' background mode
/// (the lowest priority for the disk and the processor): at a sign-in the disk is at its
/// busiest, and what the start itself and the other programs read goes first. Returns the
/// bytes asked for, `None` when Windows refused.
pub fn read_own_image_ahead() -> Option<usize> {
    windows_core::link!("kernel32.dll" "system" fn SetThreadPriority(thread: HANDLE, priority: i32) -> windows_core::BOOL);
    const THREAD_MODE_BACKGROUND_BEGIN: i32 = 0x0001_0000;
    const THREAD_MODE_BACKGROUND_END: i32 = 0x0002_0000;
    windows_core::link!("kernel32.dll" "system" fn SetThreadInformation(thread: HANDLE, class: i32, info: *const core::ffi::c_void, bytes: u32) -> windows_core::BOOL);
    const THREAD_MEMORY_PRIORITY: i32 = 0;
    const MEMORY_PRIORITY_NORMAL: u32 = 5;
    // SAFETY: the program's own image is mapped at its module handle for the whole run; the
    // priority is this thread's own.
    unsafe {
        let module = GetModuleHandleW(PCWSTR::null());
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
        // Background mode also gives the pages this thread brings in the lowest priority in
        // memory: Windows then takes them back first, before the program has used them (on a
        // test box whose memory was full of copied files the thread of the windows read the
        // file again in 7 of 7 runs). They are the program's code: the usual priority.
        let normal = MEMORY_PRIORITY_NORMAL;
        let _ = SetThreadInformation(
            GetCurrentThread(),
            THREAD_MEMORY_PRIORITY,
            (&raw const normal).cast(),
            4,
        );
        let bytes = (!module.0.is_null())
            .then(|| read_image_pages(module.0 as *const u8))
            .flatten();
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END);
        bytes
    }
}

/// Asks Windows for every page of the library image mapped at `base`; the bytes asked for.
///
/// # Safety
///
/// `base` is where a library, or a view of its file as an image, is mapped and stays mapped
/// during the call: its header is readable there, and the size of the image stands 80 bytes
/// after the PE signature.
unsafe fn read_image_pages(base: *const u8) -> Option<usize> {
    #[repr(C)]
    struct Range {
        base: *const core::ffi::c_void,
        bytes: usize,
    }
    windows_core::link!("kernel32.dll" "system" fn PrefetchVirtualMemory(process: HANDLE, ranges: usize, range: *const Range, flags: u32) -> windows_core::BOOL);
    // SAFETY: the caller's.
    unsafe {
        let pe = base.add((base.add(0x3c) as *const u32).read_unaligned() as usize);
        let bytes = (pe.add(80) as *const u32).read_unaligned() as usize;
        let range = Range {
            base: base.cast(),
            bytes,
        };
        PrefetchVirtualMemory(GetCurrentProcess(), 1, &range, 0)
            .as_bool()
            .then_some(bytes)
    }
}

/// Has Windows read the library file `path` into memory the way a load of it needs it, on
/// the calling thread, which should be a worker, without loading it: the file is mapped as
/// an image (none of its code runs), every page is asked for, and the view goes again. The
/// pages stay in Windows' memory while it has room for them, so the thread that loads the
/// library afterwards does not wait for the disk. Returns the bytes asked for; `None` when
/// the file cannot be opened or mapped, or Windows refused.
pub fn read_image_ahead(path: &std::path::Path) -> Option<usize> {
    windows_core::link!("kernel32.dll" "system" fn CreateFileMappingW(file: HANDLE, security: *const core::ffi::c_void, protect: u32, size_high: u32, size_low: u32, name: PCWSTR) -> HANDLE);
    windows_core::link!("kernel32.dll" "system" fn MapViewOfFile(mapping: HANDLE, access: u32, offset_high: u32, offset_low: u32, bytes: usize) -> *mut core::ffi::c_void);
    windows_core::link!("kernel32.dll" "system" fn UnmapViewOfFile(base: *const core::ffi::c_void) -> windows_core::BOOL);
    const PAGE_READONLY: u32 = 0x02;
    const SEC_IMAGE: u32 = 0x0100_0000;
    const FILE_MAP_READ: u32 = 0x04;
    let wide = to_wide(&path.to_string_lossy());
    // SAFETY: the handles and the view are made here and closed here; the view is an image,
    // so its header is where `read_image_pages` reads it.
    unsafe {
        let file = CreateFileW(
            PCWSTR(wide.as_ptr()),
            GENERIC_READ,
            (FILE_SHARE_READ | FILE_SHARE_DELETE) as u32,
            None,
            OPEN_EXISTING as u32,
            0,
            None,
        );
        if file.0.is_null() || file == INVALID_HANDLE_VALUE {
            return None;
        }
        let mapping = CreateFileMappingW(
            file,
            core::ptr::null(),
            PAGE_READONLY | SEC_IMAGE,
            0,
            0,
            PCWSTR::null(),
        );
        let mut bytes = None;
        if !mapping.0.is_null() {
            let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
            if !view.is_null() {
                bytes = read_image_pages(view as *const u8);
                let _ = UnmapViewOfFile(view);
            }
            let _ = CloseHandle(mapping);
        }
        let _ = CloseHandle(file);
        bytes
    }
}

/// The file of the library that an installed WebView2 runtime is used through: where the
/// runtime's own registry entry says its files are (for every user, else for this user).
/// WebView2's loader reads the same entry when an environment is asked for. `None` without
/// such an entry or without the file.
pub fn webview_library_file() -> Option<std::path::PathBuf> {
    const RRF_RT_REG_SZ: u32 = 0x02;
    const CLIENT: &str = r"Microsoft\EdgeUpdate\ClientState\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86") {
        "x86"
    } else {
        "x64"
    };
    let name = to_wide("EBWebView");
    [
        (
            HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\WOW6432Node\{CLIENT}"),
        ),
        (HKEY_CURRENT_USER, format!(r"Software\{CLIENT}")),
    ]
    .into_iter()
    .find_map(|(root, key)| {
        let key = to_wide(&key);
        let mut buf = [0u16; 520];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: the strings outlive the call; `buf` is a live out buffer of `size` bytes.
        let status = unsafe {
            RegGetValueW(
                root,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if status.0 != 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let folder = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len]));
        let file = folder
            .join("EBWebView")
            .join(arch)
            .join("EmbeddedBrowserWebView.dll");
        file.is_file().then_some(file)
    })
}

/// Loads the library file `path` into this process, on the calling thread, which should be a
/// worker; it stays loaded for the rest of the run. Other libraries it needs are looked for
/// beside it first. False when Windows could not load it.
pub fn load_library(path: &std::path::Path) -> bool {
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x8;
    let wide = to_wide(&path.to_string_lossy());
    // SAFETY: plain FFI call; the string is NUL-terminated and outlives it.
    let module =
        unsafe { LoadLibraryExW(PCWSTR(wide.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH) };
    !module.0.is_null()
}

/// Lets any process take the foreground window from this one, e.g. the running instance that
/// a second launch asks to show its settings. Only works while this process may set it.
pub fn allow_foreground_handoff() {
    // SAFETY: plain FFI call; fails harmlessly without the foreground right.
    let _ =
        unsafe { crate::store_bindings::AllowSetForegroundWindow(crate::store_bindings::ASFW_ANY) };
}

/// The program file of the process at the server end of `pipe` (a connected client handle).
pub fn pipe_server_image(pipe: &std::fs::File) -> Option<std::path::PathBuf> {
    use std::os::windows::io::AsRawHandle;
    windows_core::link!("kernel32.dll" "system" fn GetNamedPipeServerProcessId(pipe: HANDLE, pid: *mut u32) -> windows_core::BOOL);
    let mut pid = 0u32;
    // SAFETY: a plain FFI call on a live pipe handle.
    unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid) }
        .ok()
        .ok()?;
    image_path(pid)
}

/// How long ago the process at the server end of `pipe` (a connected client handle) started.
pub fn pipe_server_age(pipe: &std::fs::File) -> Option<std::time::Duration> {
    use std::os::windows::io::AsRawHandle;
    windows_core::link!("kernel32.dll" "system" fn GetNamedPipeServerProcessId(pipe: HANDLE, pid: *mut u32) -> windows_core::BOOL);
    windows_core::link!("kernel32.dll" "system" fn GetSystemTimeAsFileTime(now: *mut u64));
    let (mut pid, mut created, mut now, mut unused) = (0u32, 0u64, 0u64, 0u64);
    // SAFETY: plain FFI calls on a live pipe handle; FILETIMEs are written as u64 (same layout);
    // the process handle is closed before returning.
    unsafe {
        GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid)
            .ok()
            .ok()?;
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if process.0.is_null() {
            return None;
        }
        let ok = GetProcessTimes(process, &mut created, &mut unused, &mut unused, &mut unused);
        let _ = CloseHandle(process);
        ok.ok().ok()?;
        GetSystemTimeAsFileTime(&mut now);
    }
    // FILETIME counts 100 ns intervals.
    Some(std::time::Duration::from_nanos(
        now.saturating_sub(created) * 100,
    ))
}

/// The signed-in user as Windows names folders after them ("S-1-5-21-…"), such as the user's
/// own part of a drive's Recycle Bin.
pub fn user_sid() -> Option<String> {
    windows_core::link!("advapi32.dll" "system" fn ConvertSidToStringSidW(sid: *mut core::ffi::c_void, text: *mut PWSTR) -> windows_core::BOOL);
    // A TOKEN_USER and the SID it points to, which has at most 68 bytes.
    let mut user = [0u64; 16];
    let mut len = 0u32;
    let mut text = PWSTR::null();
    // SAFETY: plain FFI calls; `user` is as large as said, aligned for the TOKEN_USER at its
    // start, and lives while its SID is read. The token and the string are freed here.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY as u32, &mut token)
            .ok()
            .ok()?;
        let read = GetTokenInformation(
            token,
            TokenUser,
            Some(user.as_mut_ptr().cast()),
            size_of_val(&user) as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        read.ok().ok()?;
        let sid = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        ConvertSidToStringSidW(sid.0, &mut text).ok().ok()?;
        let sid = text.to_string().ok();
        LocalFree(HANDLE(text.0.cast()));
        sid
    }
}

/// Whether process `pid` runs elevated (as administrator). `None` when its token cannot be
/// read, which for another user's or an elevated process is the usual answer.
pub fn is_elevated(pid: u32) -> Option<bool> {
    // TOKEN_INFORMATION_CLASS::TokenElevation; the answer is a TOKEN_ELEVATION (one u32).
    const TOKEN_ELEVATION_CLASS: TOKEN_INFORMATION_CLASS = 20;
    // SAFETY: plain FFI calls; the process (unless it is the pseudo handle) and token handles
    // are closed before returning.
    unsafe {
        let own = pid == GetCurrentProcessId();
        let process = if own {
            GetCurrentProcess()
        } else {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
        };
        if process.0.is_null() {
            return None;
        }
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY as u32, &mut token).as_bool();
        if !own {
            let _ = CloseHandle(process);
        }
        if !opened {
            return None;
        }
        let (mut elevated, mut len) = (0u32, 0u32);
        let ok = GetTokenInformation(
            token,
            TOKEN_ELEVATION_CLASS,
            Some((&mut elevated as *mut u32).cast()),
            4,
            &mut len,
        )
        .as_bool();
        let _ = CloseHandle(token);
        ok.then_some(elevated != 0)
    }
}

/// Seconds from the start of process `pid` to the start of this one (negative when `pid`
/// started later), e.g. how long after Explorer a launch at sign-in came.
pub fn seconds_after_start_of(pid: u32) -> Option<f64> {
    // SAFETY: FILETIMEs are written as u64 (same layout) into locals.
    let created = |process: HANDLE| unsafe {
        let (mut created, mut unused) = (0u64, 0u64);
        GetProcessTimes(process, &mut created, &mut unused, &mut unused, &mut unused)
            .as_bool()
            .then_some(created)
    };
    // SAFETY: plain FFI calls; the opened process handle is closed before returning.
    let theirs = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if process.0.is_null() {
            return None;
        }
        let at = created(process);
        let _ = CloseHandle(process);
        at?
    };
    // SAFETY: GetCurrentProcess is a pseudo handle that needs no closing.
    let ours = created(unsafe { GetCurrentProcess() })?;
    // FILETIME counts 100 ns intervals.
    Some((ours as f64 - theirs as f64) / 10_000_000.0)
}

/// True when running from an MSIX package (Microsoft Store install). Packaged processes
/// get virtualized HKCU writes, so the Run-key autostart is replaced by the manifest's
/// `windows.startupTask`, which users control under Settings > Apps > Startup.
pub fn is_packaged() -> bool {
    const APPMODEL_ERROR_NO_PACKAGE: i32 = 15700;
    windows_core::link!("kernel32.dll" "system" fn GetCurrentPackageFullName(length: *mut u32, name: windows_core::PWSTR) -> i32);
    let mut len = 0u32;
    // SAFETY: querying the required length only; a null buffer is documented as valid.
    let status = unsafe { GetCurrentPackageFullName(&mut len, PWSTR::null()) };
    status != APPMODEL_ERROR_NO_PACKAGE
}

/// The family name of the package this process runs from (`Name_publisherid`), if any.
pub fn package_family_name() -> Option<String> {
    windows_core::link!("kernel32.dll" "system" fn GetCurrentPackageFamilyName(length: *mut u32, name: windows_core::PWSTR) -> i32);
    // A family name has at most 64 characters.
    let mut buffer = [0u16; 128];
    let mut length = buffer.len() as u32;
    // SAFETY: the buffer and its length in characters.
    let status = unsafe { GetCurrentPackageFamilyName(&mut length, PWSTR(buffer.as_mut_ptr())) };
    (status == 0).then(|| crate::wide::from_wide(&buffer))
}

/// Asks Windows to start this program again (without arguments) after it closed for an update:
/// a Store package update or an installer using Restart Manager. Not after a crash, a hang or
/// a reboot, where the watchdog and the startup entry take care of it.
pub fn register_restart_after_update() -> Result<()> {
    const RESTART_NO_CRASH: u32 = 1;
    const RESTART_NO_HANG: u32 = 2;
    const RESTART_NO_REBOOT: u32 = 8;
    windows_core::link!("kernel32.dll" "system" fn RegisterApplicationRestart(pwzcommandline: PCWSTR, dwflags: u32) -> windows_core::HRESULT);
    // SAFETY: a null command line is documented as valid (restart without arguments).
    unsafe {
        RegisterApplicationRestart(
            PCWSTR::null(),
            RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT,
        )
    }
    .ok()
}

/// Starts `exe` with `args` as a detached process (no console window). Returns its pid.
pub fn spawn_detached(exe: &str, args: &[&str]) -> Result<u32> {
    let mut cmd = format!("\"{exe}\"");
    for a in args {
        cmd.push(' ');
        cmd.push('"');
        cmd.push_str(a);
        cmd.push('"');
    }
    let mut cmd_w = to_wide(&cmd);
    let exe_w = to_wide(exe);
    let si = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: buffers outlive the call; handles are closed afterwards.
    unsafe {
        let ok = CreateProcessW(
            PCWSTR(exe_w.as_ptr()),
            Some(PWSTR(cmd_w.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW as u32,
            None,
            PCWSTR::null(),
            &si,
            &mut pi,
        );
        if !ok.as_bool() {
            return Err(Error::from_thread());
        }
        let _ = CloseHandle(pi.hThread);
        let _ = CloseHandle(pi.hProcess);
        Ok(pi.dwProcessId)
    }
}

#[repr(C)]
struct ProcessEntry {
    size: u32,
    usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    exe: [u16; 260],
}

windows_core::link!("kernel32.dll" "system" fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE);
windows_core::link!("kernel32.dll" "system" fn Process32FirstW(snapshot: HANDLE, entry: *mut ProcessEntry) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn Process32NextW(snapshot: HANDLE, entry: *mut ProcessEntry) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> windows_core::BOOL);

/// Every running process: its id, its parent's id and its program name in lowercase.
fn processes() -> Vec<(u32, u32, String)> {
    const TH32CS_SNAPPROCESS: u32 = 2;
    let mut found = Vec::new();
    // SAFETY: plain FFI calls on a snapshot closed below; the entry's size is set first.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot.0.is_null() || snapshot.0 as isize == -1 {
            return found;
        }
        let mut e: ProcessEntry = core::mem::zeroed();
        e.size = core::mem::size_of::<ProcessEntry>() as u32;
        let mut more = Process32FirstW(snapshot, &mut e).as_bool();
        while more {
            let len = e.exe.iter().position(|c| *c == 0).unwrap_or(e.exe.len());
            let exe = String::from_utf16_lossy(&e.exe[..len]).to_lowercase();
            found.push((e.pid, e.parent, exe));
            more = Process32NextW(snapshot, &mut e).as_bool();
        }
        let _ = CloseHandle(snapshot);
    }
    found
}

/// The process named `exe` (in lowercase) that this process started, if one runs.
/// Debug builds, for tests: every process named `exe` that descends from this one stands still
/// for `hold` (suspended at once, resumed by a thread of its own). Returns how many.
#[cfg(debug_assertions)]
pub fn test_hold_descendants(exe: &str, hold: std::time::Duration) -> usize {
    windows_core::link!("ntdll.dll" "system" fn NtSuspendProcess(process: HANDLE) -> i32);
    windows_core::link!("ntdll.dll" "system" fn NtResumeProcess(process: HANDLE) -> i32);
    const PROCESS_SUSPEND_RESUME: u32 = 0x0800;
    let all = processes();
    let mut ours = vec![current_pid()];
    let mut held = Vec::new();
    // Parents come before their children often, not always: until nothing new is found.
    loop {
        let before = ours.len();
        for (pid, parent, name) in &all {
            if ours.contains(parent) && !ours.contains(pid) {
                ours.push(*pid);
                if name.eq_ignore_ascii_case(exe) {
                    // SAFETY: plain FFI calls; the handle is closed by the thread below.
                    let h = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME, false, *pid) };
                    if !h.0.is_null() {
                        unsafe { NtSuspendProcess(h) };
                        held.push(h.0 as usize);
                    }
                }
            }
        }
        if ours.len() == before {
            break;
        }
    }
    let n = held.len();
    std::thread::spawn(move || {
        std::thread::sleep(hold);
        for h in held {
            // SAFETY: handles opened above, used by this thread alone from here on.
            unsafe {
                NtResumeProcess(HANDLE(h as _));
                let _ = CloseHandle(HANDLE(h as _));
            }
        }
    });
    n
}

pub fn child_process(exe: &str) -> Option<u32> {
    let ours = current_pid();
    let mut all = processes().into_iter();
    all.find(|(_, parent, name)| *parent == ours && name == exe)
        .map(|p| p.0)
}

/// The program names (`spotify.exe`, in lowercase) that run in this sign-in session, each once.
pub fn running_programs() -> Vec<String> {
    let session = |pid: u32| {
        let mut id = u32::MAX;
        // SAFETY: plain FFI call with an out parameter.
        unsafe { ProcessIdToSessionId(pid, &mut id) }
            .as_bool()
            .then_some(id)
    };
    let ours = session(current_pid());
    let mut found = Vec::new();
    for (pid, _, exe) in processes() {
        if !found.contains(&exe) && session(pid) == ours {
            found.push(exe);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// The count grows with each file the process deletes, and stands while it does nothing
    /// with files; a process id that is not there has none.
    #[test]
    fn io_operations_count_the_files_a_process_deletes() {
        let dir = std::env::temp_dir().join(format!("pf-io-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<_> = (0..50).map(|i| dir.join(format!("{i}.txt"))).collect();
        files.iter().for_each(|f| std::fs::write(f, "x").unwrap());
        let me = std::process::id();
        let before = io_operations(me).unwrap();
        files.iter().for_each(|f| std::fs::remove_file(f).unwrap());
        let after = io_operations(me).unwrap();
        assert!(after >= before + 50, "{before} then {after}");
        std::fs::remove_dir(&dir).unwrap();
        assert_eq!(io_operations(0), None);
    }

    /// The thread's own time goes on while it works and stands while it waits, and it does
    /// not run ahead of the clock (the frequency it is counted with is the processor's).
    #[test]
    fn thread_run_time_counts_work_and_not_waiting() {
        let Some(start) = thread_run_time() else {
            return println!("thread run time: Windows names no processor frequency here");
        };
        let began = Instant::now();
        let mut looks = 0u64;
        while thread_run_time().unwrap() < start + Duration::from_millis(20) {
            looks += 1;
        }
        let clock = began.elapsed();
        assert!(
            clock >= Duration::from_millis(18),
            "20 ms of run time within {clock:?} on the clock"
        );
        let before = thread_run_time().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let waited = thread_run_time().unwrap() - before;
        assert!(
            waited < Duration::from_millis(20),
            "100 ms of waiting counted as {waited:?}"
        );
        println!(
            "thread run time: 20 ms of work took {clock:?} on the clock ({looks} looks), 100 ms of waiting counted as {waited:?}"
        );
    }
}
