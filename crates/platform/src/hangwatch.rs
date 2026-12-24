//! Notices when the UI thread stops answering messages for as long as Windows takes before it
//! calls a program "not responding", and writes to the log which command it was running and
//! where it was stuck (`module+rva` return addresses, as for a crash), so a report of a freeze
//! says where. A thread that stays stuck inside another program's module (a shell extension
//! that never returns) is not coming back: after 30 more checks the process ends itself, and
//! the watchdog starts PecoFence again.

use crate::bindings::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Windows marks a window "not responding" after 5 s without messages. `PECOFENCE_HANG_MS`
/// sets another time: the desktop tests ask for 300, so that every stall a user would feel is
/// written down with its stack, and the kit fails the job (scripts/wintest/guard.ps1).
///
/// With `PECOFENCE_HANG_MS` set the watch is also sharper in two ways, for the tests alone (a
/// released build has the 5 s, the sent message and a look every second, and ends itself
/// only by those):
/// - it asks again a tenth of the time after an answer (30 ms at 300), where it waited half
///   the time: a stall of 300 to 450 ms was written down only when a look happened to fall
///   into its first part (one of 380 ms was not), and now every stall from about 330 ms on is;
/// - it asks by a posted message (`answer_probe`), which the thread answers only by taking
///   messages from its queue, as it does for input and painting. A sent message is also
///   answered while the thread waits somewhere that serves sent messages alone (a call into
///   another process' COM object), with the windows standing still. A menu, a dialog and a
///   move or size loop take posted messages and answer both.
const HANG_MS: u32 = 5000;
/// The posted probe: its registered message (0: the watch asks by a sent message), the
/// number of the newest one the window procedure took, and the event set at that.
static PROBE_MESSAGE: AtomicU32 = AtomicU32::new(0);
static PROBE_TAKEN: AtomicUsize = AtomicUsize::new(0);
static PROBE_EVENT: AtomicUsize = AtomicUsize::new(0);
/// `GetLastError` after a message for a window that no longer exists.
const ERROR_INVALID_WINDOW_HANDLE: u32 = 1400;
/// A UI thread still stuck inside another program's module after this many one-second checks
/// in a row (after the first five seconds) ends the process. A count and no clock: a PC that
/// slept through a check has failed one check, however long it slept.
const END_AFTER_CHECKS: u32 = 30;
/// The exit code of a program Windows closed as not responding; the watchdog starts PecoFence
/// again after it.
const NOT_RESPONDING: u32 = 0xCFFF_FFFF;
/// Enough to reach our own frames below a deep shell call (feedback #109 showed 48, all in
/// the shell).
const MAX_FRAMES: usize = 128;
/// How much of the stuck thread's stack is copied for the scan.
const STACK_COPY: usize = 64 * 1024;
/// `CONTEXT_FULL` on x64: control, integer and floating-point registers.
const CONTEXT_FULL: u32 = 0x0010_000B;

/// A command that has kept the UI thread from its messages for this long is written down
/// with where the thread stands (`watch_slow_commands`).
const SLOW_COMMAND_MS: u32 = 1000;

/// The command the UI thread is running, if any (see [`running`]).
static RUNNING: Mutex<Option<String>> = Mutex::new(None);
/// When that command began, in ms on [`clock_ms`]; 0 while none runs.
static RUNNING_SINCE: AtomicU64 = AtomicU64::new(0);

/// Milliseconds on a clock of this process that never reads 0.
fn clock_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}
/// A crash is being handled (`crashlog`'s filter runs): the crashed thread answers no more
/// and the dump's writer stops every thread, and neither is a hang.
static CRASHING: AtomicBool = AtomicBool::new(false);

/// The program ends and takes the watched window away itself (`App::leave_the_process`): an
/// ask that is still out is no stall, and the watch ends without a word.
static ENDING: AtomicBool = AtomicBool::new(false);

pub fn ending() {
    ENDING.store(true, Ordering::Relaxed);
}

/// The crash filter has begun: the watch says nothing from here on. Its "UI thread not
/// responding", written after the crash line when the dump took longer than the watch's
/// time, made the next start's usage record read a crash as a run that stopped answering.
pub fn crash_begun() {
    CRASHING.store(true, Ordering::Relaxed);
}

/// Records the command the UI thread starts now, or `None` when it is done.
pub fn running(command: Option<&str>) {
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = command.map(str::to_string);
    let since = if command.is_some() { clock_ms() } else { 0 };
    RUNNING_SINCE.store(since, Ordering::Relaxed);
}

/// The command the UI thread is running, for a crash line. Never waits: a crash on the UI
/// thread while it held the lock would wait forever.
pub fn running_command() -> Option<String> {
    match RUNNING.try_lock() {
        Ok(command) => command.clone(),
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner().clone(),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// Starts watching `hwnd`, a window of the calling (UI) thread.
pub fn start(hwnd: HWND) {
    let (mut low, mut high) = (0u64, 0u64);
    // SAFETY: plain FFI calls; the out-pointers are locals.
    let thread = unsafe {
        GetCurrentThreadStackLimits(&mut low, &mut high);
        GetCurrentThreadId()
    };
    let hwnd = hwnd.0 as usize;
    let asked_ms = (std::env::var("PECOFENCE_HANG_MS").ok())
        .and_then(|ms| ms.parse::<u32>().ok())
        .filter(|ms| (50..=60_000).contains(ms));
    let hang_ms = asked_ms.unwrap_or(HANG_MS);
    // The posted probe: the tests' watch asks by it (see `HANG_MS`), and the browser's watch
    // does in every run.
    let probe = {
        // SAFETY: plain FFI calls; the name is a wide literal.
        let (message, event) = unsafe {
            (
                RegisterWindowMessageW(windows_core::w!("PecoFence.HangProbe")),
                CreateEventW(None, false, false, windows_core::PCWSTR::null()),
            )
        };
        PROBE_EVENT.store(event.0 as usize, Ordering::Relaxed);
        PROBE_MESSAGE.store(message, Ordering::Relaxed);
        message != 0 && !event.0.is_null()
    };
    let posted = asked_ms.is_some() && probe;
    let _ = std::thread::Builder::new()
        .name("hang watch".into())
        .spawn(move || watch(HWND(hwnd as *mut _), thread, (low, high), hang_ms, posted));
    if probe {
        let _ = std::thread::Builder::new()
            .name("browser watch".into())
            .spawn(move || watch_browser(HWND(hwnd as *mut _), thread, (low, high)));
    }
    // With the tests' time the watch above writes every stall from that time on already.
    if probe && asked_ms.is_none() {
        let _ = std::thread::Builder::new()
            .name("slow command watch".into())
            .spawn(move || watch_slow_commands(HWND(hwnd as *mut _), thread, (low, high)));
    }
    // Marks the log as one of a version that also writes `process exiting` when it ends.
    tracing::info!(hang_ms, "hang watch started");
    if posted {
        tracing::debug!(
            "hang watch: asks by a posted message, a tenth of the time after each answer"
        );
    }
}

/// How many web plugin pages there are, and the windows that have, or are getting, the
/// browser's own window as a child (Settings, the smart fence editor): `watch_browser`.
static BROWSER_PAGES: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static BROWSER_HOSTS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// How many checks in a row, about 0.9 s each, the browser may give no answer.
const BROWSER_SILENT_CHECKS: u32 = 5;

/// A web plugin's page was asked of WebView2 (`there`), or is gone.
pub fn browser_page(there: bool) {
    let by = if there { 1 } else { -1 };
    BROWSER_PAGES.fetch_add(by, Ordering::Relaxed);
}

/// WebView2 was asked for a browser window inside `host` (`there`), or `host` is gone.
pub fn browser_host(host: HWND, there: bool) {
    let mut hosts = BROWSER_HOSTS.lock().unwrap_or_else(|e| e.into_inner());
    hosts.retain(|&h| h != host.0 as usize);
    if there {
        hosts.push(host.0 as usize);
    }
}

/// The first window inside `parent`, at any depth, whose process `of` accepts. The browser's
/// window in Settings or in the smart fence editor sits inside a window of WebView2's library,
/// which is this process' own (`Chrome_WidgetWin_0`, then the browser's `Chrome_WidgetWin_1`).
fn inside(parent: HWND, of: &dyn Fn(u32) -> bool) -> Option<HWND> {
    let mut child = None;
    loop {
        // SAFETY: plain FFI enumeration of the child windows.
        let next = unsafe {
            FindWindowExW(
                Some(parent),
                child,
                windows_core::PCWSTR::null(),
                windows_core::PCWSTR::null(),
            )
        };
        if next.0.is_null() {
            return None;
        }
        if of(crate::desktop::window_pid(next)) {
            return Some(next);
        }
        if let Some(found) = inside(next, of) {
            return Some(found);
        }
        child = Some(next);
    }
}

/// Whether the browser's window inside `host` answers within `ms`; true when there is none.
/// Asked before `host` is hidden or destroyed: both take the keyboard from that window, and
/// Windows waits for its thread there without a limit.
pub fn browser_answers(host: HWND, ms: u32) -> bool {
    let own = std::process::id();
    // Messages of other threads wait meanwhile: each one taken in between made the wait longer
    // (0.3 s for 20 ms with the window sized by another program all the time).
    const SMTO_BLOCK: u32 = 1;
    inside(host, &|pid| pid != own).and_then(|w| answers(w, ms, SMTO_BLOCK)) != Some(false)
}

thread_local! {
    /// The windows whose browser gives no answer (`part_at_press`), each with whether its input
    /// was taken apart from the browser's. Each on its own: Windows counts, and joins the two
    /// threads once for every window with one of the browser's inside.
    static PARTED: std::cell::RefCell<Vec<(HWND, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
    static PRESS_HOOK: std::cell::Cell<HHOOK> =
        const { std::cell::Cell::new(HHOOK(std::ptr::null_mut())) };
}

/// Until `press_hook_off`, a press of a mouse button takes the input of this thread and of the
/// browser's window inside `host` apart. Windows joins them because the one window is a child
/// of the other, and while the browser gives no answer no click on a window of this thread is
/// handled: a right-click on a fence stood as long as the browser was silent. Not before a
/// press: with the input apart, another program that puts `host` in front held this thread as
/// long (17 of 68 closes after touch input).
pub fn part_at_press(host: HWND) {
    press_hook_off();
    PARTED.with_borrow_mut(|parted| {
        if !parted.iter().any(|(h, _)| *h == host) {
            parted.push((host, false));
        }
    });
    // SAFETY: a low-level hook needs no module handle.
    PRESS_HOOK.set(unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(part_proc), None, 0) });
}

/// The same before this thread takes the keyboard for a window of its own without a press (Peek
/// from the command line). Nothing while the browser answers.
pub fn part_now() {
    if PRESS_HOOK.get().0.is_null() {
        return;
    }
    let mut hosts = Vec::new();
    PARTED.with_borrow_mut(|parted| {
        for (host, apart) in parted.iter_mut().filter(|(_, apart)| !apart) {
            *apart = true;
            hosts.push(*host);
        }
    });
    for host in hosts {
        join_input(host, false);
    }
}

pub fn press_hook_off() {
    let hook = PRESS_HOOK.replace(HHOOK(std::ptr::null_mut()));
    if !hook.0.is_null() {
        // SAFETY: balances SetWindowsHookExW.
        unsafe {
            let _ = UnhookWindowsHookEx(hook);
        }
    }
}

unsafe extern "system" fn part_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let down = [
        WM_LBUTTONDOWN,
        WM_RBUTTONDOWN,
        WM_MBUTTONDOWN,
        WM_XBUTTONDOWN,
    ];
    if code >= 0 && down.contains(&(wparam.0 as _)) {
        part_now();
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Joins the input again that a press took apart for `host`: keys do not reach the page without.
/// `by` is the window it is joined with: `host` itself, or, when that one is gone, another one
/// of the same browser (Windows took that one's apart with it), unless it is apart itself.
pub fn join_again(host: HWND, by: HWND) {
    let (apart, waits) = PARTED.with_borrow_mut(|parted| {
        let at = parted.iter().position(|(h, _)| *h == host);
        let apart = at.is_some_and(|at| parted.swap_remove(at).1);
        (apart && !parted.contains(&(by, true)), !parted.is_empty())
    });
    if !waits {
        press_hook_off();
    }
    if apart {
        join_input(by, true);
    }
}

fn join_input(host: HWND, join: bool) {
    let own = std::process::id();
    if let Some(browser) = inside(host, &|pid| pid != own) {
        // SAFETY: plain FFI calls; no process id is asked for.
        unsafe {
            let theirs = GetWindowThreadProcessId(browser, None);
            let _ = AttachThreadInput(theirs, GetCurrentThreadId(), join);
        }
    }
}

/// A window of the process `pid`, to ask whether its thread answers: a top-level one, else one
/// of its message-only windows.
fn browser_window(pid: u32) -> Option<HWND> {
    let of = |w: &HWND| crate::desktop::window_pid(*w) == pid;
    let top = crate::desktop::top_level_windows().into_iter().find(of);
    top.or_else(|| {
        let mut prev = None;
        loop {
            // SAFETY: plain FFI enumeration of the message-only windows.
            let next = unsafe {
                FindWindowExW(
                    Some(HWND_MESSAGE),
                    prev,
                    windows_core::PCWSTR::null(),
                    windows_core::PCWSTR::null(),
                )
            };
            if next.0.is_null() || of(&next) {
                return (!next.0.is_null()).then_some(next);
            }
            prev = Some(next);
        }
    })
}

/// Ends a browser process that gives no answer while PecoFence waits for it. In Settings and
/// the smart fence editor the browser's window is a child of PecoFence's window and has the
/// keyboard, so every call of Windows that changes the focus or what is shown (the hand-over
/// of the keyboard to the page, closing or minimizing the window, a menu on a fence) waits
/// for the browser's thread without any limit, and after a click the fences get no mouse; a
/// web plugin fence waits when its page is closed, and WebView2's own library waits while it
/// makes a page. The browser is the `msedgewebview2.exe` that this process started; while a
/// page or such a window is there, it is asked every 0.4 s whether it answers within half a
/// second. After five such checks in a row without an answer (about 4.5 s) it is ended when
/// the UI thread takes no posted message either, or when one
/// of those windows is open (the fences may get no mouse then, with the UI thread answering);
/// WebView2 then tells every page, and each is made again (`Command::HostBrowserGone`,
/// `Command::WebPageFailed`). A browser that only web plugin fences use and nobody waits for
/// is left alone, however long it gives no answer.
///
/// With such a window open and the browser's window not inside it yet, the UI thread
/// answering, nothing waits either, and the browser gets twice as long. A browser that made a
/// web plugin's profile gave no answer for five seconds in about every eighth start and then
/// went on by itself: its main thread waited for Edge's lists of trackers, which nothing read
/// (the environment is made without tracking prevention since, `settings_host`; a WebView2
/// that waits for something else may come). Ended in its fifth second because Settings had
/// just been opened, one had a successor that was as silent while WebView2's library made its
/// window a child of Settings (`SetWindowLongPtrW` of the style, which Windows sends to the
/// browser's thread), and the UI thread stood there for 5.1 s.
fn watch_browser(ui: HWND, thread: u32, stack: (u64, u64)) {
    windows_core::link!("kernel32.dll" "system" fn TerminateProcess(process: HANDLE, code: u32) -> windows_core::BOOL);
    let (mut silent, mut pid, mut window) = (0u32, 0u32, HWND::default());
    let (mut last_end, mut no_window): (Option<Instant>, u32) = (None, 0);
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let hosts = (BROWSER_HOSTS.lock().unwrap_or_else(|e| e.into_inner())).clone();
        let host_open = !hosts.is_empty();
        if !host_open && BROWSER_PAGES.load(Ordering::Relaxed) <= 0 {
            silent = 0;
            continue;
        }
        if !crate::desktop::is_window(window) || crate::desktop::window_pid(window) != pid {
            pid = crate::process::child_process("msedgewebview2.exe").unwrap_or(0);
            let found = if pid == 0 { None } else { browser_window(pid) };
            window = found.unwrap_or_default();
        }
        // A browser that is starting has no window yet, and cannot be asked: nothing of
        // PecoFence waits for it or shares a window with it at that stage.
        if window.0.is_null() && pid != 0 && std::mem::replace(&mut no_window, pid) != pid {
            tracing::debug!(
                browser_pid = pid,
                host_open,
                "browser process has no window to ask yet"
            );
        }
        if window.0.is_null() || answers(window, 500, SMTO_NORMAL as u32) != Some(false) {
            // It answered, or there is none (yet, or any more).
            if silent > 1 {
                tracing::debug!(silent_checks = silent, "browser process answers again");
            }
            silent = 0;
            continue;
        }
        silent += 1;
        // For ten minutes after an ending the browser gets four times as long: one that is
        // slow on this PC, not stuck, comes through at its next start.
        let patient = last_end.is_some_and(|t| t.elapsed() < Duration::from_secs(600));
        if silent < BROWSER_SILENT_CHECKS * if patient { 4 } else { 1 } {
            continue;
        }
        let ui_waits = takes_posted(ui, 300) == Some(false);
        if !ui_waits && !host_open {
            continue;
        }
        let in_host = hosts
            .iter()
            .any(|&host| inside(HWND(host as *mut _), &|p| p == pid).is_some());
        if !ui_waits && !in_host && silent < BROWSER_SILENT_CHECKS * 2 {
            continue;
        }
        let at = if ui_waits {
            let frames = thread_stack(thread, stack);
            frames[..frames.len().min(4)].join(" < ").replace("  ", "")
        } else {
            String::new()
        };
        const PROCESS_TERMINATE: u32 = 1;
        // SAFETY: plain FFI calls; the handle is closed here.
        let ended = unsafe {
            let process = OpenProcess(PROCESS_TERMINATE, false, pid);
            let ended = !process.0.is_null() && TerminateProcess(process, 1).as_bool();
            let _ = CloseHandle(process);
            ended
        };
        tracing::warn!(
            browser_pid = pid,
            pid = std::process::id(),
            silent_checks = silent,
            ui_waits,
            host_open,
            in_host,
            command = running_command().as_deref().unwrap_or("none"),
            %at,
            ended,
            "browser process ended: it gave no answer while PecoFence waited for it; its pages are made again"
        );
        (silent, window, last_end) = (0, HWND::default(), Some(Instant::now()));
    }
}

/// The window procedure's part of the posted probe: whether `msg` is the probe, which is
/// answered by having been taken from the queue (`seq` is its number, the message's wParam).
pub fn answer_probe(msg: u32, seq: usize) -> bool {
    let probe = PROBE_MESSAGE.load(Ordering::Relaxed);
    if probe == 0 || msg != probe {
        return false;
    }
    PROBE_TAKEN.fetch_max(seq, Ordering::Relaxed);
    // SAFETY: the event was made in `start` and is never closed.
    unsafe {
        let _ = SetEvent(HANDLE(PROBE_EVENT.load(Ordering::Relaxed) as *mut _));
    }
    true
}

/// Whether `hwnd` answered a WM_NULL within `ms`; `None` when the window is gone.
fn answers(hwnd: HWND, ms: u32, flags: u32) -> Option<bool> {
    let mut result = 0usize;
    // SAFETY: WM_NULL carries nothing; the result pointer is a local.
    let sent = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_NULL as u32,
            WPARAM(0),
            LPARAM(0),
            flags,
            ms,
            Some(&mut result),
        )
    };
    if sent.0 != 0 {
        return Some(true);
    }
    // SAFETY: plain FFI call.
    (unsafe { GetLastError() } == ERROR_TIMEOUT as u32).then_some(false)
}

/// Whether the thread of `hwnd` took a posted probe from its queue within `ms`; `None` when
/// the window is gone. A probe that was not taken stays in the queue and is taken later: only
/// the number tells whether this one was.
fn takes_posted(hwnd: HWND, ms: u32) -> Option<bool> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed) + 1;
    let probe = PROBE_MESSAGE.load(Ordering::Relaxed);
    let event = HANDLE(PROBE_EVENT.load(Ordering::Relaxed) as *mut _);
    // SAFETY: plain FFI calls.
    unsafe {
        if !PostMessageW(Some(hwnd), probe, WPARAM(seq), LPARAM(0)).as_bool() {
            // A full queue (ten thousand messages not taken) is no answer either.
            return (GetLastError() != ERROR_INVALID_WINDOW_HANDLE).then_some(false);
        }
    }
    let asked = Instant::now();
    loop {
        if PROBE_TAKEN.load(Ordering::Relaxed) >= seq {
            return Some(true);
        }
        let left = ms.saturating_sub(asked.elapsed().as_millis() as u32);
        if left == 0 {
            return Some(false);
        }
        // SAFETY: plain FFI call on the event made in `start`.
        unsafe { WaitForSingleObject(event, left) };
    }
}

/// Writes where the UI thread stands once a command has kept it from its messages for a
/// second, one line for each such stall. The App's "slow command" line that follows says how
/// long the command took, and nothing said where: a user's log had a command of 1.8 s
/// (feedback #310), and the watch below writes a stack only after 5 s. While a command runs,
/// the thread is asked by a posted message whether it takes its messages: a command that
/// opened a menu or a dialog does and waits for the user there, which is no stall. The looks
/// are a quarter of a second apart, so a command of 1.25 s and more is written down for sure
/// and one between 1 and 1.25 s when a look falls into its first part. Nothing is asked
/// while no command runs: the UI thread is not woken for this.
fn watch_slow_commands(hwnd: HWND, thread: u32, stack: (u64, u64)) {
    loop {
        std::thread::sleep(Duration::from_millis(250));
        if RUNNING_SINCE.load(Ordering::Relaxed) == 0 {
            continue;
        }
        match takes_posted(hwnd, SLOW_COMMAND_MS) {
            Some(true) => continue,
            None => return,
            Some(false) => {}
        }
        if CRASHING.load(Ordering::Relaxed) {
            return;
        }
        // The command that runs now: the one that began the second, or one handled right
        // after it without a message taken between them.
        let since = RUNNING_SINCE.load(Ordering::Relaxed);
        let command = running_command();
        if since != 0 {
            let frames = thread_stack(thread, stack);
            let name = command.as_deref().unwrap_or("none");
            tracing::info!(
                running_ms = clock_ms().saturating_sub(since),
                command = name,
                stack = %frames.join("\n"),
                "UI thread took no message for a second inside a command: where it stands"
            );
        }
        // One line for this stall: the next look is when the thread takes its messages again.
        while takes_posted(hwnd, 1000) == Some(false) {}
    }
}

fn watch(hwnd: HWND, thread: u32, stack: (u64, u64), hang_ms: u32, posted: bool) {
    let elapsed_ms = |since: Instant| since.elapsed().as_millis() as u64;
    let answers = |ms: u32| {
        if posted {
            takes_posted(hwnd, ms)
        } else {
            answers(hwnd, ms, SMTO_NORMAL as u32)
        }
    };
    // Asked again within half the time (a second at most), so that a stall of that length is
    // not missed between two asks; the tests ask a tenth of the time after an answer, so that
    // none much over the time is (see `HANG_MS`).
    let pause = if posted {
        hang_ms / 10
    } else {
        (hang_ms / 2).min(1000)
    };
    loop {
        std::thread::sleep(Duration::from_millis(u64::from(pause)));
        let started = Instant::now();
        // Asked in two halves, and the thread's stack is taken between them. The stack taken
        // at the limit names what runs then: a stall that ends just over the limit is over by
        // that time, and its record named what came after it (the desktop anchor's timer in a
        // record of 335 ms, of which 248 ms were inside WebView2's own code and 81 ms in the
        // hiding of Settings' window; the anchor's part was 5 ms).
        let half = hang_ms / 2;
        match answers(half) {
            Some(true) => continue,
            None => return,
            Some(false) => {}
        }
        let halfway = thread_stack(thread, stack);
        match answers(hang_ms - half) {
            Some(true) => continue,
            None => return,
            Some(false) => {}
        }
        if CRASHING.load(Ordering::Relaxed) {
            tracing::debug!("hang watch: a crash is being handled; nothing is written");
            return;
        }
        if ENDING.load(Ordering::Relaxed) {
            tracing::debug!(
                "hang watch: the program ends and has taken its windows away; the watch ends"
            );
            return;
        }
        let command = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let name = command.as_deref().unwrap_or("none");
        tracing::warn!(
            ms = elapsed_ms(started),
            command = name,
            "UI thread not responding"
        );
        let frames = thread_stack(thread, stack);
        tracing::warn!(stack = %frames.join("\n"), "UI thread stack");
        tracing::warn!(at_ms = half, stack = %halfway.join("\n"), "UI thread stack halfway to the limit");
        let mut failed = 0u32;
        while answers(1000) == Some(false) {
            failed += 1;
            if failed.is_multiple_of(END_AFTER_CHECKS) {
                end_if_stuck_in_other_module(thread, stack, name);
            }
        }
        tracing::info!(
            ms = elapsed_ms(started),
            command = name,
            "UI thread responding again"
        );
    }
}

/// The stuck thread's instruction pointer and the return addresses on the top of its stack,
/// as `module+rva`. The thread is suspended only to read its registers and copy that part of
/// its stack; nothing else runs meanwhile, because anything more (the system's unwinder, the
/// loader, the heap) may wait for a lock the stopped thread holds, and the watch would then
/// never resume it. The copy is scanned afterwards: a value counts as a return address when
/// it points into a loaded module right behind a call instruction. Every real frame shows, in
/// order, but older return addresses left on the stack show between them (in a 7 s test
/// stall, 24 of 41 frames).
fn thread_stack(thread: u32, stack: (u64, u64)) -> Vec<String> {
    stack_lines(&thread_stack_addresses(thread, stack))
}

/// Addresses as the lines of a `stack` log field (`module+rva` each).
fn stack_lines(addresses: &[u64]) -> Vec<String> {
    addresses
        .iter()
        .map(|&pc| format!("  {}", crate::crashlog::locate_unpinned(pc)))
        .collect()
}

/// Ends the process when the UI thread is stuck inside another program's module: nothing
/// brings it back, and the fences stayed frozen until the user ended PecoFence in Task
/// Manager (feedback #103, #109). The watchdog starts PecoFence again. Left alone: a wait in
/// PecoFence's own code or in a Windows file (a slow disk, a busy Explorer), which ends by
/// itself, and a run under a debugger.
fn end_if_stuck_in_other_module(thread: u32, stack: (u64, u64), name: &str) {
    windows_core::link!("kernel32.dll" "system" fn IsDebuggerPresent() -> windows_core::BOOL);
    windows_core::link!("kernel32.dll" "system" fn TerminateProcess(process: HANDLE, code: u32) -> windows_core::BOOL);
    // SAFETY: plain FFI call.
    if unsafe { IsDebuggerPresent() }.as_bool() {
        tracing::info!(
            command = name,
            "UI thread still not responding: left alone under a debugger"
        );
        return;
    }
    let addresses = thread_stack_addresses(thread, stack);
    let Some((frame, at)) = stuck_in_other_module(&addresses) else {
        tracing::info!(
            command = name,
            "UI thread still not responding: not inside another program's module, left alone"
        );
        return;
    };
    let frames = stack_lines(&addresses);
    // The fields of crashlog's line, so that the next start reads it the same way. `frame`:
    // which line of `stack` decided (0 is where the thread stands); the scan also yields
    // older return addresses left on the stack, and one of those far down would be a doubt.
    let owner = "other";
    tracing::error!(
        at = %at,
        command = name,
        module_owner = owner,
        frame,
        stack = %frames.join("\n"),
        "HANG: ending to restart"
    );
    pecofence_core::log_file::written(pecofence_core::log_file::LINE_WAIT);
    // SAFETY: plain FFI call on this process.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), NOT_RESPONDING);
    }
}

/// Where the thread is stuck when that is another program's module: the index of that frame
/// in `addresses` and its `module+rva`. Whose
/// code it is stuck in: the innermost frame outside Windows' own files (the frames above it
/// are the system call it waits in). `None` when that frame is PecoFence's or when there is
/// none.
fn stuck_in_other_module(addresses: &[u64]) -> Option<(usize, String)> {
    for (frame, &pc) in addresses.iter().enumerate() {
        let Some(module) = crate::crashlog::module_holding(pc) else {
            continue;
        };
        let path = crate::crashlog::module_path(Some(module));
        match crate::crashlog::module_owner(&path) {
            "windows" => continue,
            "other" => return Some((frame, crate::crashlog::locate_unpinned(pc))),
            _ => return None,
        }
    }
    None
}

/// [`thread_stack`] as addresses.
fn thread_stack_addresses(thread: u32, (low, high): (u64, u64)) -> Vec<u64> {
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    let mut copy = vec![0u64; STACK_COPY / 8];
    let mut words = 0;
    let mut rip = 0;
    // SAFETY: the thread is resumed before the handle is closed; the copy reads the stopped
    // thread's committed stack from its stack pointer up, within its bounds and `copy`'s length.
    unsafe {
        let handle = OpenThread(
            (THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT) as u32,
            false,
            thread,
        );
        if handle.0.is_null() {
            return Vec::new();
        }
        if SuspendThread(handle) != u32::MAX {
            let mut ctx = Aligned(CONTEXT {
                ContextFlags: CONTEXT_FULL,
                ..Default::default()
            });
            if GetThreadContext(handle, &mut ctx.0).as_bool() && (low..high).contains(&ctx.0.Rsp) {
                rip = ctx.0.Rip;
                words = (((high - ctx.0.Rsp) / 8) as usize).min(copy.len());
                std::ptr::copy_nonoverlapping(ctx.0.Rsp as *const u64, copy.as_mut_ptr(), words);
            }
            ResumeThread(handle);
        }
        let _ = CloseHandle(handle);
    }
    if rip == 0 {
        return Vec::new();
    }
    std::iter::once(rip)
        .chain(
            copy[..words]
                .iter()
                .copied()
                .filter(|&v| after_call(v))
                .take(MAX_FRAMES),
        )
        .collect()
}

/// Whether `addr` points into a loaded module right behind a call instruction: `call rel32`,
/// or `call` through a register or memory operand (`FF /2`, 2, 3, 6 or 7 bytes long).
fn after_call(addr: u64) -> bool {
    let Some(module) = crate::crashlog::module_holding(addr) else {
        return false;
    };
    if addr < module.0 as u64 + 8 {
        return false;
    }
    // The module may be unloaded meanwhile (it is not pinned): ReadProcessMemory fails then,
    // where a plain read would fault.
    let mut code = [0u8; 7];
    let mut read = 0usize;
    // SAFETY: the buffer is a local of the stated length; the source is checked by the call.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            (addr - 7) as *const core::ffi::c_void,
            code.as_mut_ptr().cast(),
            code.len(),
            Some(&mut read),
        )
    };
    if !ok.as_bool() || read != code.len() {
        return false;
    }
    let b = |back: u64| code[code.len() - back as usize];
    let modrm = |back: u64, modbits: u8| {
        b(back) == 0xFF && b(back - 1) >> 6 == modbits && (b(back - 1) >> 3) & 7 == 2
    };
    b(5) == 0xE8
        || modrm(2, 0b11)
        || modrm(2, 0b00)
        || modrm(3, 0b01)
        || (b(6) == 0xFF && b(5) == 0x15)
        || modrm(6, 0b10)
        || (modrm(7, 0b10) && b(6) & 7 == 0b100)
}
