//! Where the UI thread spends the wait between a right-click on an icon and the menu on
//! screen. Windows builds its part of that menu from its own entries and from the menu
//! extensions of the installed programs, all called one after another on the UI thread, and
//! the log had only the total: 0.35 to 2.4 s on a PC with WPS Office, PowerToys, AutoCAD and
//! others (feedback #251). A watch looks at the UI thread every few milliseconds from the
//! command to the menu's first idle moment and counts whose code it is in: another program's
//! module (a menu extension), a Windows file, or PecoFence itself. It only looks: no
//! extension is called more often or in another way because of it.

use crate::bindings::*;
use crate::hangwatch::{Registers, stopped_thread};
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The pause between two looks at the UI thread.
const EVERY: Duration = Duration::from_millis(4);
/// A watch ends by itself after this long (a menu that never comes on screen; a thread that
/// is stuck for good is the hang watch's).
const LONGEST: Duration = Duration::from_secs(20);
/// How much of the UI thread's stack a look copies: enough to reach PecoFence's own frame
/// below a deep call into the shell.
const STACK_COPY: usize = 256 * 1024;
const MAX_FRAMES: usize = 256;
/// Windows files nearly every call passes through. A look that finds Windows files only
/// counts for the innermost one that is not among these, so the line says which part of
/// Windows worked (`windows.storage.dll`, `propsys.dll`) rather than `ntdll.dll` every time.
/// COM's own file is not among them: a wait for another process, such as the helper Windows
/// starts for a packaged app's menu command, then shows as `combase.dll`.
const PLUMBING: [&str; 12] = [
    "ntdll.dll",
    "kernelbase.dll",
    "kernel32.dll",
    "win32u.dll",
    "user32.dll",
    "gdi32.dll",
    "gdi32full.dll",
    "ucrtbase.dll",
    "msvcrt.dll",
    "rpcrt4.dll",
    "advapi32.dll",
    "sechost.dll",
];

thread_local! {
    /// The watch running for this (UI) thread: its stop flag.
    static RUNNING: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    /// On the watch's own thread: the copy of the UI thread's stack that the walk reads
    /// from (the address it was copied from, the copy, its length in bytes).
    static STACK: Cell<(u64, *const u8, usize)> = const { Cell::new((0, std::ptr::null(), 0)) };
}

/// A module's part of a watch: in how many looks the UI thread was in its code.
pub struct Share {
    /// The module's file name.
    pub module: String,
    /// `windows`, `pecofence` or `other` (see `crashlog::module_owner`).
    pub owner: &'static str,
    pub looks: u32,
}

/// A running watch of the thread that started it.
pub struct Watch {
    stop: Arc<AtomicBool>,
    looker: Option<std::thread::JoinHandle<(Vec<Share>, Duration)>>,
}

impl Watch {
    /// Starts watching the calling thread. The watch ends when the popup menu shown next on
    /// this thread is idle for the first time ([`on_screen`]), at [`finish`](Self::finish),
    /// or after `LONGEST`.
    pub fn start() -> Self {
        let (mut low, mut high) = (0u64, 0u64);
        // SAFETY: plain FFI calls; the out-pointers are locals.
        let thread = unsafe {
            GetCurrentThreadStackLimits(&mut low, &mut high);
            GetCurrentThreadId()
        };
        let stop = Arc::new(AtomicBool::new(false));
        RUNNING.with(|r| *r.borrow_mut() = Some(stop.clone()));
        let flag = stop.clone();
        let looker = std::thread::Builder::new()
            .name("menu time".into())
            .spawn(move || look(thread, (low, high), &flag))
            .ok();
        Self { stop, looker }
    }

    /// Ends the watch and returns every module's share, the largest first, and the time one
    /// look stands for.
    pub fn finish(mut self) -> (Vec<Share>, Duration) {
        self.stop.store(true, Ordering::Release);
        self.looker
            .take()
            .and_then(|l| l.join().ok())
            .unwrap_or_default()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        RUNNING.with(|r| r.borrow_mut().take());
    }
}

/// The popup menu of this thread is on screen: the wait its watch measures is over.
pub(crate) fn on_screen() {
    if let Some(stop) = RUNNING.with(|r| r.borrow_mut().take()) {
        stop.store(true, Ordering::Release);
    }
}

/// A module the watched thread was seen in.
struct Seen {
    base: u64,
    file: String,
    owner: &'static str,
    plumbing: bool,
    looks: u32,
}

/// The watch's own thread: looks at `thread` every `EVERY` until `stop` is set.
fn look(thread: u32, limits: (u64, u64), stop: &AtomicBool) -> (Vec<Share>, Duration) {
    let started = Instant::now();
    let mut copy = vec![0u64; STACK_COPY / 8];
    let mut seen: Vec<Seen> = Vec::new();
    let mut looks = 0u32;
    while started.elapsed() < LONGEST {
        std::thread::sleep(EVERY);
        if stop.load(Ordering::Acquire) {
            break;
        }
        let Some((registers, words)) = stopped_thread(thread, limits, &mut copy) else {
            continue;
        };
        looks += 1;
        if let Some(at) = whose(&registers, &copy[..words], &mut seen) {
            seen[at].looks += 1;
        }
    }
    let per_look = started.elapsed().checked_div(looks).unwrap_or_default();
    let mut shares: Vec<Share> = seen
        .into_iter()
        .filter(|s| s.looks > 0)
        .map(|s| Share {
            module: s.file,
            owner: s.owner,
            looks: s.looks,
        })
        .collect();
    shares.sort_by_key(|s| std::cmp::Reverse(s.looks));
    (shares, per_look)
}

/// Whose code the stopped thread was in, as an index into `seen`. Its frames are walked from
/// the innermost out to PecoFence's own first frame. Another program's module among them
/// takes the look, the outermost one: the menu extension Windows called, whatever that
/// extension called in turn. With none, the innermost Windows file that is not plumbing
/// takes it, and failing that the innermost module.
fn whose(registers: &Registers, stack: &[u64], seen: &mut Vec<Seen>) -> Option<usize> {
    let (mut extension, mut windows, mut innermost) = (None, None, None);
    for pc in frames(registers, stack) {
        let Some(at) = module_of(pc, seen) else {
            continue;
        };
        innermost.get_or_insert(at);
        match seen[at].owner {
            "pecofence" => break,
            "other" => extension = Some(at),
            _ if windows.is_none() && !seen[at].plumbing => windows = Some(at),
            _ => {}
        }
    }
    extension.or(windows).or(innermost)
}

windows_core::link!("kernel32.dll" "system" fn RtlLookupFunctionEntry(pc: u64, base: *mut u64, history: *mut core::ffi::c_void) -> *mut core::ffi::c_void);

/// The module that holds `pc`, as an index into `seen` (added when new).
fn module_of(pc: u64, seen: &mut Vec<Seen>) -> Option<usize> {
    let mut base = 0u64;
    // SAFETY: plain FFI call; the out-pointer is a local. It reads Windows' table of the
    // loaded modules' functions and takes no loader lock.
    unsafe { RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut()) };
    if base == 0 {
        base = crate::crashlog::module_holding(pc)?.0 as u64;
    }
    if let Some(at) = seen.iter().position(|s| s.base == base) {
        return Some(at);
    }
    // A module unloaded since the look has no path any more.
    let path = crate::crashlog::module_path(Some(HINSTANCE(base as *mut core::ffi::c_void)));
    if path.is_empty() {
        return None;
    }
    let file = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
    let owner = crate::crashlog::module_owner(&path);
    let plumbing = owner == "windows" && PLUMBING.iter().any(|p| file.eq_ignore_ascii_case(p));
    seen.push(Seen {
        base,
        file,
        owner,
        plumbing,
        looks: 0,
    });
    Some(seen.len() - 1)
}

/// The return addresses of the stopped thread, innermost first, unwound from its registers
/// over the copy of its stack. The thread runs again meanwhile, so Windows' unwinder reads
/// through [`read_memory`]: the stack from the copy, everything else (the modules' unwind
/// tables) from the process, where a failed read is an answer and no fault.
fn frames(registers: &Registers, stack: &[u64]) -> Vec<u64> {
    let mut context = Registers(registers.0);
    STACK.with(|s| s.set((context.0.Rsp, stack.as_ptr().cast(), stack.len() * 8)));
    let mut frame = STACKFRAME64::default();
    frame.AddrPC.Offset = context.0.Rip;
    frame.AddrPC.Mode = AddrModeFlat;
    frame.AddrFrame.Offset = context.0.Rbp;
    frame.AddrFrame.Mode = AddrModeFlat;
    frame.AddrStack.Offset = context.0.Rsp;
    frame.AddrStack.Mode = AddrModeFlat;
    let mut out = Vec::with_capacity(64);
    for _ in 0..MAX_FRAMES {
        // SAFETY: dbghelp's stack walk over a copy of the registers; every read goes through
        // `read_memory`, and the function tables come from Windows' own lookup.
        let ok = unsafe {
            StackWalk64(
                IMAGE_FILE_MACHINE_AMD64 as u32,
                GetCurrentProcess(),
                GetCurrentThread(),
                &mut frame,
                (&mut context.0 as *mut CONTEXT).cast(),
                Some(read_memory),
                Some(function_entry),
                Some(module_base),
                None,
            )
        };
        if !ok.as_bool() || frame.AddrPC.Offset == 0 {
            break;
        }
        out.push(frame.AddrPC.Offset);
    }
    STACK.with(|s| s.set((0, std::ptr::null(), 0)));
    out
}

unsafe extern "system" fn read_memory(
    _process: HANDLE,
    address: u64,
    buffer: *mut core::ffi::c_void,
    size: u32,
    read: *mut u32,
) -> windows_core::BOOL {
    let (low, copy, bytes) = STACK.with(|s| s.get());
    let inside = address >= low && address - low + size as u64 <= bytes as u64;
    // SAFETY: the caller's buffer holds `size` bytes; the copy is read within its length,
    // and any other address through ReadProcessMemory, which checks it.
    let done = unsafe {
        if inside {
            std::ptr::copy_nonoverlapping(
                copy.add((address - low) as usize),
                buffer.cast::<u8>(),
                size as usize,
            );
            true
        } else {
            let mut n = 0usize;
            ReadProcessMemory(
                GetCurrentProcess(),
                address as *const core::ffi::c_void,
                buffer,
                size as usize,
                Some(&mut n),
            )
            .as_bool()
                && n == size as usize
        }
    };
    if !read.is_null() {
        // SAFETY: the caller's out-pointer, checked for null.
        unsafe { *read = if done { size } else { 0 } };
    }
    windows_core::BOOL(done as i32)
}

unsafe extern "system" fn function_entry(_process: HANDLE, pc: u64) -> *mut core::ffi::c_void {
    let mut base = 0u64;
    // SAFETY: plain FFI call; the out-pointer is a local.
    unsafe { RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut()) }
}

unsafe extern "system" fn module_base(_process: HANDLE, pc: u64) -> u64 {
    let mut base = 0u64;
    // SAFETY: as above.
    unsafe { RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut()) };
    if base == 0 {
        base = crate::crashlog::module_holding(pc).map_or(0, |m| m.0 as u64);
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thread that waits inside a Windows call it made from this program is seen in a
    /// Windows file, look after look, and the walk reaches the program's own frame.
    #[test]
    fn a_waiting_thread_is_seen_in_the_windows_file_it_waits_in() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let waiting = std::thread::spawn(move || {
            let (mut low, mut high) = (0u64, 0u64);
            // SAFETY: plain FFI calls; the out-pointers are locals.
            let thread = unsafe {
                GetCurrentThreadStackLimits(&mut low, &mut high);
                GetCurrentThreadId()
            };
            sender.send((thread, (low, high))).unwrap();
            std::thread::sleep(Duration::from_millis(1500));
        });
        let (thread, limits) = receiver.recv().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let mut copy = vec![0u64; STACK_COPY / 8];
        let (registers, words) = stopped_thread(thread, limits, &mut copy).expect("stopped");
        let pcs = frames(&registers, &copy[..words]);
        let mut seen = Vec::new();
        let found: Vec<usize> = pcs
            .iter()
            .filter_map(|&pc| module_of(pc, &mut seen))
            .collect();
        let modules: Vec<String> = found
            .iter()
            .map(|&at| format!("{} ({})", seen[at].file, seen[at].owner))
            .collect();
        // ntdll's wait, the sleep in kernelbase, then this test program, up to the thread's
        // start in kernel32 and ntdll.
        assert!(pcs.len() >= 4, "frames: {modules:?}");
        assert!(modules[0].starts_with("ntdll.dll"), "frames: {modules:?}");
        assert!(
            modules.iter().any(|m| m.ends_with("(pecofence)")),
            "frames: {modules:?}"
        );
        assert!(
            modules.last().is_some_and(|m| m.starts_with("ntdll.dll")),
            "frames: {modules:?}"
        );
        let at = whose(&registers, &copy[..words], &mut seen).expect("a module");
        assert_eq!(seen[at].owner, "windows", "{}", seen[at].file);
        // The whole watch, from another thread: every look lands in a Windows file.
        let stop = AtomicBool::new(false);
        let (shares, per_look) = std::thread::scope(|s| {
            let looker = s.spawn(|| look(thread, limits, &stop));
            std::thread::sleep(Duration::from_millis(300));
            stop.store(true, Ordering::Release);
            looker.join().unwrap()
        });
        let looks: u32 = shares.iter().map(|s| s.looks).sum();
        assert!(looks >= 10, "looks {looks}, per look {per_look:?}");
        assert!(shares.iter().all(|s| s.owner == "windows"));
        waiting.join().unwrap();
    }
}
