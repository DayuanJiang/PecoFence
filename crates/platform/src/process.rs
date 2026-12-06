//! Process helpers: spawn a detached helper, wait for a process to exit.

use crate::bindings::*;
use crate::wide::to_wide;
use windows_core::{Error, PCWSTR, PWSTR, Result};

const SYNCHRONIZE: u32 = 0x0010_0000;

windows_core::link!("kernel32.dll" "system" fn GetProcessTimes(process: HANDLE, created: *mut u64, exited: *mut u64, kernel: *mut u64, user: *mut u64) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn TerminateProcess(process: HANDLE, code: u32) -> windows_core::BOOL);
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

/// Attends the process with `pid` until it has ended: returns its exit code, how long it ran
/// and whether it was ended here. `None` at once if it cannot be opened. When the process
/// crashes, its dump is written here, from outside (`crashlog::DumpLink`), on a thread of its
/// own; a process whose dump was begun and is not written `crashlog::DUMP_LIMIT` later,
/// whoever writes it, is ended here with the exit code `crashlog::DUMP_STUCK`.
pub fn attend(pid: u32) -> Option<(u32, std::time::Duration, bool)> {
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
        ok.then_some((code, ran, stuck))
    }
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
    #[repr(C)]
    struct Range {
        base: *const core::ffi::c_void,
        bytes: usize,
    }
    windows_core::link!("kernel32.dll" "system" fn PrefetchVirtualMemory(process: HANDLE, ranges: usize, range: *const Range, flags: u32) -> windows_core::BOOL);
    windows_core::link!("kernel32.dll" "system" fn FreeLibrary(module: HMODULE) -> windows_core::BOOL);
    let wide = to_wide(name);
    let mut module = HMODULE::default();
    // SAFETY: the library is held (flags 0 count a reference) while its header is read and
    // its pages are asked for; the header of a loaded library is readable, and the size of
    // the image stands 80 bytes after the PE signature.
    unsafe {
        if !GetModuleHandleExW(0, PCWSTR(wide.as_ptr()), &mut module).as_bool() {
            return None;
        }
        let base = module.0 as *const u8;
        let pe = base.add((base.add(0x3c) as *const u32).read_unaligned() as usize);
        let bytes = (pe.add(80) as *const u32).read_unaligned() as usize;
        let range = Range {
            base: base.cast(),
            bytes,
        };
        let read = PrefetchVirtualMemory(GetCurrentProcess(), 1, &range, 0).as_bool();
        let _ = FreeLibrary(module);
        read.then_some(bytes)
    }
}

/// Lets any process take the foreground window from this one, e.g. the running instance that
/// a second launch asks to show its settings. Only works while this process may set it.
pub fn allow_foreground_handoff() {
    // SAFETY: plain FFI call; fails harmlessly without the foreground right.
    let _ =
        unsafe { crate::store_bindings::AllowSetForegroundWindow(crate::store_bindings::ASFW_ANY) };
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

/// The program names (`spotify.exe`, in lowercase) that run in this sign-in session, each once.
pub fn running_programs() -> Vec<String> {
    const TH32CS_SNAPPROCESS: u32 = 2;
    let session = |pid: u32| {
        let mut id = u32::MAX;
        // SAFETY: plain FFI call with an out parameter.
        unsafe { ProcessIdToSessionId(pid, &mut id) }
            .as_bool()
            .then_some(id)
    };
    let ours = session(current_pid());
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
            if !found.contains(&exe) && session(e.pid) == ours {
                found.push(exe);
            }
            more = Process32NextW(snapshot, &mut e).as_bool();
        }
        let _ = CloseHandle(snapshot);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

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
