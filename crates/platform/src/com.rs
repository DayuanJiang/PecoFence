//! COM / OLE apartment initialization.

use crate::bindings::*;
use windows_core::Result;

/// Keeps OLE initialized (single-threaded apartment) on the current thread.
///
/// Must be created on the UI thread **before** the composition dispatcher queue and
/// before any WebView2 environment, so that `RegisterDragDrop` works.
pub struct OleGuard(());

impl OleGuard {
    pub fn init() -> Result<Self> {
        // SAFETY: plain FFI call; S_FALSE (already initialized) is a success code.
        unsafe { OleInitialize(core::ptr::null()).ok()? };
        Ok(Self(()))
    }
}

impl Drop for OleGuard {
    fn drop(&mut self) {
        // SAFETY: balances the successful OleInitialize in `init`.
        unsafe { OleUninitialize() };
    }
}

/// A single-threaded apartment for a long-lived worker thread (no OLE: no drag and drop or
/// clipboard there). Its wait must pump messages: [`sta_channel`].
pub struct StaGuard(());

impl StaGuard {
    pub fn init() -> Result<Self> {
        // SAFETY: plain FFI call; S_FALSE (already initialized) is a success code.
        unsafe {
            CoInitializeEx(
                None,
                COINIT_APARTMENTTHREADED as u32 | COINIT_DISABLE_OLE1DDE as u32,
            )
            .ok()?
        };
        Ok(Self(()))
    }
}

impl Drop for StaGuard {
    fn drop(&mut self) {
        // SAFETY: balances CoInitializeEx.
        unsafe { CoUninitialize() };
    }
}

struct StaShared<T> {
    items: std::sync::Mutex<std::collections::VecDeque<T>>,
    /// Auto-reset event: set when an item is queued (a HANDLE kept as an integer).
    event: isize,
}

impl<T> Drop for StaShared<T> {
    fn drop(&mut self) {
        // SAFETY: the event came from CreateEventW and is closed once, with the last owner.
        unsafe {
            let _ = CloseHandle(HANDLE(self.event as *mut core::ffi::c_void));
        }
    }
}

/// Sends work to an STA worker ([`sta_channel`]).
pub struct StaSender<T>(std::sync::Arc<StaShared<T>>);

/// The STA worker's end of [`sta_channel`].
pub struct StaReceiver<T>(std::sync::Arc<StaShared<T>>);

/// A queue for a long-lived STA worker: [`StaReceiver::recv`] waits for the next item with
/// MsgWaitForMultipleObjects and dispatches the thread's messages meanwhile, so COM's hidden
/// window there answers (another program's broadcast SendMessage would stall on it otherwise).
pub fn sta_channel<T>() -> (StaSender<T>, StaReceiver<T>) {
    // SAFETY: plain FFI call; an unnamed auto-reset event.
    let event = unsafe { CreateEventW(None, false, false, windows_core::PCWSTR::null()) };
    let shared = std::sync::Arc::new(StaShared {
        items: std::sync::Mutex::new(std::collections::VecDeque::new()),
        event: event.0 as isize,
    });
    (StaSender(shared.clone()), StaReceiver(shared))
}

impl<T> StaSender<T> {
    pub fn send(&self, item: T) {
        self.0
            .items
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(item);
        // SAFETY: the event lives as long as `self.0`.
        unsafe {
            let _ = SetEvent(HANDLE(self.0.event as *mut core::ffi::c_void));
        }
    }
}

impl<T> StaReceiver<T> {
    /// The next item, pumping the thread's messages while there is none.
    pub fn recv(&self) -> T {
        windows_core::link!("user32.dll" "system" fn MsgWaitForMultipleObjects(count: u32, handles: *const HANDLE, all: windows_core::BOOL, ms: u32, mask: u32) -> u32);
        const QS_ALLINPUT: u32 = 0x04FF;
        loop {
            if let Some(item) = self
                .0
                .items
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front()
            {
                return item;
            }
            let event = HANDLE(self.0.event as *mut core::ffi::c_void);
            // SAFETY: one live event handle; `msg` is a live out-struct for PeekMessageW.
            unsafe {
                MsgWaitForMultipleObjects(1, &event, false.into(), u32::MAX, QS_ALLINPUT);
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE as u32).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

/// Why [`StaReceiver::recv_within`] came back without an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoItem {
    /// The limit passed.
    Late,
    /// The thread was told to quit (`WM_QUIT`, posted again for the loop outside).
    Quit,
}

impl<T> StaReceiver<T> {
    /// [`recv`](Self::recv) with an end: the next item, handling every message of this thread
    /// while there is none, for `limit` at most (`None`: as long as it takes). On the UI
    /// thread this is a message loop like the one inside a dialog of Windows: the fences
    /// work, and calls into the thread's apartment are answered.
    pub fn recv_within(
        &self,
        limit: Option<std::time::Duration>,
    ) -> std::result::Result<T, NoItem> {
        windows_core::link!("user32.dll" "system" fn MsgWaitForMultipleObjects(count: u32, handles: *const HANDLE, all: windows_core::BOOL, ms: u32, mask: u32) -> u32);
        const QS_ALLINPUT: u32 = 0x04FF;
        let deadline = limit.map(|l| std::time::Instant::now() + l);
        loop {
            let item = self
                .0
                .items
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front();
            if let Some(item) = item {
                return Ok(item);
            }
            let ms = match deadline.map(|d| d.saturating_duration_since(std::time::Instant::now()))
            {
                Some(left) if left.is_zero() => return Err(NoItem::Late),
                Some(left) => left.as_millis().min(60_000) as u32 + 1,
                None => u32::MAX,
            };
            let event = HANDLE(self.0.event as *mut core::ffi::c_void);
            // SAFETY: one live event handle; `msg` is a live out-struct for PeekMessageW.
            unsafe {
                MsgWaitForMultipleObjects(1, &event, false.into(), ms, QS_ALLINPUT);
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE as u32).as_bool() {
                    if msg.message == WM_QUIT as u32 {
                        PostQuitMessage(msg.wParam.0 as i32);
                        return Err(NoItem::Quit);
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

/// Initializes a multithreaded apartment on a worker thread (icon extraction etc.).
pub struct MtaGuard(());

impl MtaGuard {
    pub fn init() -> Result<Self> {
        // SAFETY: plain FFI call.
        unsafe {
            CoInitializeEx(
                None,
                COINIT_MULTITHREADED as u32 | COINIT_DISABLE_OLE1DDE as u32,
            )
            .ok()?
        };
        Ok(Self(()))
    }
}

impl Drop for MtaGuard {
    fn drop(&mut self) {
        // SAFETY: balances CoInitializeEx.
        unsafe { CoUninitialize() };
    }
}

/// From here on COM leaves a crash inside a call that came into this process to the process:
/// by itself it catches the fault in the called code and answers the caller with an error,
/// and the process goes on in whatever state the fault left. For the shell helper, which is
/// there to take the crashes of other programs' code: its crash line names the module, its
/// dump is written, and it ends. False when COM did not take the setting.
pub fn leave_crashes_in_calls() -> bool {
    // IGlobalOptions (objidlbase.h): COMGLB_EXCEPTION_HANDLING = COMGLB_EXCEPTION_DONOT_HANDLE_ANY.
    const GLOBAL_OPTIONS: windows_core::GUID =
        windows_core::GUID::from_u128(0x0000034b_0000_0000_c000_000000000046);
    const IGLOBAL_OPTIONS: windows_core::GUID =
        windows_core::GUID::from_u128(0x0000015b_0000_0000_c000_000000000046);
    type Set =
        unsafe extern "system" fn(*mut core::ffi::c_void, u32, usize) -> windows_core::HRESULT;
    windows_core::link!("ole32.dll" "system" fn CoCreateInstance(class: *const windows_core::GUID, outer: *mut core::ffi::c_void, context: u32, iid: *const windows_core::GUID, out: *mut *mut core::ffi::c_void) -> windows_core::HRESULT);
    let mut options = core::ptr::null_mut();
    // SAFETY: a COM object made here; `Set` is the fourth entry of its table (after
    // IUnknown's three); the object is released when `held` goes.
    unsafe {
        if CoCreateInstance(
            &GLOBAL_OPTIONS,
            core::ptr::null_mut(),
            1,
            &IGLOBAL_OPTIONS,
            &mut options,
        )
        .is_err()
        {
            return false;
        }
        use windows_core::Interface;
        let held = windows_core::IUnknown::from_raw(options);
        let table = *(options as *const *const Set);
        (*table.add(3))(held.as_raw(), 1, 2).is_ok()
    }
}

// IMessageFilter (objidl.h) as COM calls it.
mod calls_pump {
    #![allow(non_snake_case)]
    use crate::bindings::*;
    type Raw = *mut core::ffi::c_void;

    windows_core::interface_decl! {
        unsafe trait IPumpFilter(IPumpFilter_Vtbl, IPumpFilter_Impl) : windows_core::IUnknown
            = 0x00000016_0000_0000_c000_000000000046
        {
            unsafe fn HandleInComingCall(&self, kind: u32, caller: Raw, tick: u32, info: Raw) -> u32;
            unsafe fn RetryRejectedCall(&self, callee: Raw, tick: u32, reject: u32) -> u32;
            unsafe fn MessagePending(&self, callee: Raw, tick: u32, pending: u32) -> u32;
        }
    }

    thread_local! {
        /// The exit code of a WM_QUIT that a pump of this thread took: posted again when
        /// that pump ends, for the loop outside the call.
        pub static QUIT_TAKEN: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
    }

    /// `keys_and_mouse`: the keys and the mouse are handled as well.
    pub struct Pump {
        pub keys_and_mouse: bool,
    }

    windows_core::implement_decl! {
        impl Pump as pub Pump_Impl: [IPumpFilter]
    }

    impl IPumpFilter_Impl for Pump_Impl {
        /// Every call into this thread is taken (SERVERCALL_ISHANDLED), as without a filter.
        unsafe fn HandleInComingCall(&self, _: u32, _: Raw, _: u32, _: Raw) -> u32 {
            0
        }
        /// A call the other side turned away is given up, as without a filter.
        unsafe fn RetryRejectedCall(&self, _: Raw, _: u32, _: u32) -> u32 {
            u32::MAX
        }
        /// A message waits in this thread's queue while a call is out: every waiting message
        /// is handled here, and the call goes on (PENDINGMSG_WAITNOPROCESS). Without the keys
        /// and the mouse, those stay in the queue for the loop that waits for them.
        ///
        /// WM_QUIT (PecoFence is told to quit while the call is out) gives the call up
        /// (PENDINGMSG_CANCELCALL): the loop that ends the program is outside the call, and
        /// the message is posted again when the pump ends. Handled like any message it was
        /// lost, and PecoFence stayed for ever with its fences faded out.
        unsafe fn MessagePending(&self, _: Raw, _: u32, _: u32) -> u32 {
            // The quit of a session's end is posted while COM's own loop looks at the queue:
            // that loop keeps WM_QUIT back until the call has returned, and this one never
            // sees it.
            if crate::window::quit_posted() {
                tracing::info!(
                    "a call to another thread or process is given up: PecoFence was told to quit while it was out"
                );
                return 0;
            }
            // The messages of the mouse outside a window's own area, the keys, the mouse.
            const INPUT: [(u32, u32); 3] = [(0x00A0, 0x00AD), (0x0100, 0x0109), (0x0200, 0x020E)];
            let ranges: &[(u32, u32)] = if self.keys_and_mouse {
                &[(0, 0)]
            } else {
                &[
                    (0, INPUT[0].0 - 1),
                    (INPUT[0].1 + 1, INPUT[1].0 - 1),
                    (INPUT[1].1 + 1, INPUT[2].0 - 1),
                    (INPUT[2].1 + 1, u32::MAX),
                ]
            };
            let mut msg = MSG::default();
            // SAFETY: `msg` is a live out-struct.
            unsafe {
                for &(from, to) in ranges {
                    while PeekMessageW(&mut msg, None, from, to, PM_REMOVE as u32).as_bool() {
                        if msg.message == WM_QUIT as u32 {
                            QUIT_TAKEN.set(Some(msg.wParam.0 as i32));
                            tracing::info!(
                                "a call to another thread or process is given up: WM_QUIT came while it was out"
                            );
                            return 0;
                        }
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            1
        }
    }
}

/// While this lives, the calling thread (a single-threaded apartment) runs its message loop
/// inside the calls it makes into other processes: without it COM lets only paints and
/// timers through while a call is out, so a call that waits for a person at a window of the
/// other process would hold every fence. The filter that was there before comes back when
/// this is dropped.
pub struct CallsPump(*mut core::ffi::c_void);

windows_core::link!("ole32.dll" "system" fn CoRegisterMessageFilter(filter: *mut core::ffi::c_void, before: *mut *mut core::ffi::c_void) -> windows_core::HRESULT);

impl CallsPump {
    pub fn start() -> Result<Self> {
        Self::start_with(true)
    }

    /// As [`CallsPump::start`], but the keys and the mouse stay in the queue: for a call made
    /// from inside a drag, whose own loop waits for the button to go up and for Esc. Handled
    /// here, the button's release never reached that loop, and the drop came when the mouse
    /// next moved.
    pub fn start_without_input() -> Result<Self> {
        Self::start_with(false)
    }

    fn start_with(keys_and_mouse: bool) -> Result<Self> {
        use windows_core::Interface;
        let filter: calls_pump::IPumpFilter = calls_pump::Pump { keys_and_mouse }.into();
        let mut before = core::ptr::null_mut();
        // SAFETY: a live object, which COM keeps a reference to, and an out value.
        unsafe { CoRegisterMessageFilter(filter.as_raw(), &mut before).ok()? };
        Ok(Self(before))
    }
}

impl Drop for CallsPump {
    fn drop(&mut self) {
        use windows_core::Interface;
        let mut ours = core::ptr::null_mut();
        // SAFETY: the filter that was registered before (or none) goes back; ours comes out
        // with a reference, which is released here, and so is the one `start` got.
        unsafe {
            let _ = CoRegisterMessageFilter(self.0, &mut ours);
            for held in [ours, self.0] {
                if !held.is_null() {
                    drop(windows_core::IUnknown::from_raw(held));
                }
            }
            if let Some(code) = calls_pump::QUIT_TAKEN.take() {
                PostQuitMessage(code);
            }
        }
    }
}
