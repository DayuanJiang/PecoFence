//! Shell change notifications (`SHChangeNotifyRegister`): the channel Explorer's own views use
//! to learn that the Recycle Bin filled up or emptied, or that a desktop namespace item was
//! added or removed. Folder watchers see neither.

use crate::bindings::*;
use crate::wide::to_wide;
use std::cell::RefCell;
use windows_core::{Error, HRESULT, PCWSTR, Result};

thread_local! {
    /// The notices released on this thread since `take_seen`: (event, how many).
    static SEEN: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
}

fn note_seen(event: u32) {
    SEEN.with(|s| {
        let mut s = s.borrow_mut();
        if let Some((_, n)) = s.iter_mut().find(|(e, _)| *e == event) {
            *n += 1;
        } else if s.len() < 32 {
            s.push((event, 1));
        }
    });
}

/// The notices released since the last call, by event (the `SHCNE_` value), most first:
/// "0x2000 212, 0x8000 3" (0x2000 is SHCNE_UPDATEITEM, 0x1000 UPDATEDIR, 0x8000 UPDATEIMAGE).
/// For the App's busy line: GitHub #270, where a notice came every 0.6 s and the log could
/// not say which.
pub fn take_seen() -> String {
    let mut all = SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()));
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    all.iter()
        .map(|(event, n)| format!("{event:#x} {n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

const E_FAIL: HRESULT = HRESULT(0x8000_4005_u32 as i32);

/// A live registration; dropping it deregisters.
pub struct ShellChangeWatch {
    id: u32,
}

impl ShellChangeWatch {
    /// Makes the shell post `message` to `hwnd` for changes under the Recycle Bin (files
    /// recycled from anywhere, the bin emptied) and for the desktop namespace's own entries.
    /// `wparam`/`lparam` of each message must be handed to [`ShellChangeWatch::release`].
    pub fn register_desktop(hwnd: HWND, message: u32) -> Result<Self> {
        let bin = to_wide(&format!("::{}", crate::shell::RECYCLE_BIN_CLSID));
        let mut bin_pidl: LPITEMIDLIST = std::ptr::null_mut();
        // SAFETY: the string outlives the call; the id list is freed below.
        let hr = unsafe {
            SHParseDisplayName(PCWSTR(bin.as_ptr()), None, &mut bin_pidl, SFGAOF(0), None)
        };
        if hr.is_err() {
            return Err(Error::from_hresult(hr));
        }
        if bin_pidl.is_null() {
            return Err(Error::from_hresult(E_FAIL));
        }
        // The desktop root is the empty id list (a single zero `cb`).
        let root: [u16; 1] = [0];
        let entries = [
            SHChangeNotifyEntry {
                pidl: bin_pidl as LPCITEMIDLIST,
                fRecursive: true.into(),
            },
            SHChangeNotifyEntry {
                pidl: root.as_ptr().cast(),
                fRecursive: false.into(),
            },
        ];
        let events = SHCNE_UPDATEDIR
            | SHCNE_UPDATEITEM
            | SHCNE_UPDATEIMAGE
            | SHCNE_CREATE
            | SHCNE_DELETE
            | SHCNE_MKDIR
            | SHCNE_RMDIR
            | SHCNE_RENAMEITEM
            | SHCNE_RENAMEFOLDER
            | SHCNE_ATTRIBUTES
            | SHCNE_ASSOCCHANGED;
        // SAFETY: `entries` and the id lists they point to outlive the call (the shell copies
        // them); `hwnd` is a live window on this thread.
        let id = unsafe {
            SHChangeNotifyRegister(
                hwnd,
                SHCNRF_ShellLevel | SHCNRF_NewDelivery,
                events,
                message,
                entries.len() as i32,
                entries.as_ptr(),
            )
        };
        // SAFETY: the id list came from SHParseDisplayName.
        unsafe { ILFree(Some(bin_pidl)) };
        if id == 0 {
            return Err(Error::from_hresult(E_FAIL));
        }
        Ok(Self { id })
    }

    /// Frees the shared memory behind one delivered message (`SHCNRF_NewDelivery`). Of the
    /// payload only the event is read: it is counted (`take_seen`) and returned. Any event
    /// means "look again"; [`icons_changed`] says which ones are about icons.
    pub fn release(wparam: usize, lparam: isize) -> u32 {
        let handle = HANDLE(wparam as *mut core::ffi::c_void);
        let mut pidls: *mut LPITEMIDLIST = std::ptr::null_mut();
        let mut event = 0i32;
        // SAFETY: `wparam`/`lparam` are the handle and process id the shell posted; the lock
        // is released right away.
        unsafe {
            let lock =
                SHChangeNotification_Lock(handle, lparam as u32, &mut pidls, Some(&mut event));
            if !lock.0.is_null() {
                let _ = SHChangeNotification_Unlock(lock);
            }
        }
        note_seen(event as u32);
        event as u32
    }
}

/// True for the notices after which Explorer reads icons again: a file association changed
/// (`SHCNE_ASSOCCHANGED`, which installers send when they are done) or an image of the system
/// image list changed (`SHCNE_UPDATEIMAGE`).
pub fn icons_changed(event: u32) -> bool {
    event & (SHCNE_ASSOCCHANGED | SHCNE_UPDATEIMAGE) as u32 != 0
}

impl Drop for ShellChangeWatch {
    fn drop(&mut self) {
        // SAFETY: `id` came from SHChangeNotifyRegister and is deregistered once.
        unsafe {
            let _ = SHChangeNotifyDeregister(self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notices_are_counted_by_event_and_start_again_after_they_are_read() {
        for event in [0x2000, 0x8000, 0x2000, 0x2000] {
            note_seen(event);
        }
        assert_eq!(take_seen(), "0x2000 3, 0x8000 1");
        assert_eq!(take_seen(), "");
    }
}

windows_core::link!("shell32.dll" "system" fn SHChangeNotifySuspendResume(suspend: windows_core::BOOL, pidl: *const core::ffi::c_void, recursive: windows_core::BOOL, reserved: u32) -> windows_core::BOOL);

/// Lets Windows' file change notices flow again after a process died inside a file operation.
/// While Windows deletes, copies or moves, its file operation holds the notices of the folders
/// it works in back (`SHChangeNotifySuspendResume`) and lets them go when it is done. A process
/// that dies inside the operation never lets them go: from then on Windows' desktop and every
/// File Explorer window no longer follow their folders (a new file shows after F5 only), until
/// Explorer starts again. Measured on Windows Server 2025 (build 26100) with the shell
/// helper's process ended by a copy hook that crashed while a folder on the desktop was
/// deleted: Windows' desktop listed no new file for the rest of Explorer's run, and kept the
/// rows of files that were gone. The holds are counted: that one delete left two (two resumes
/// for everything under the desktop's root brought the desktop back within 1.5 s, one did not;
/// a resume for the desktop folder alone, or without "and everything below", changed nothing),
/// and a resume with nothing held changes nothing (three in a row, then one hold and one resume:
/// as it should be). This gives back what the dead process owed, twice over, since Windows does
/// not say how many holds an operation has: a transfer between two folders may hold more than
/// a delete. False when Windows refused.
pub fn resume_after_lost_operation() -> bool {
    /// Twice the two holds measured for a delete.
    const RESUMES: u32 = 4;
    // The desktop's root is the id list with no id in it: one empty entry.
    let root = [0u8; 4];
    // SAFETY: a valid, empty id list that outlives the calls.
    (0..RESUMES).fold(true, |ok, _| {
        ok & unsafe {
            SHChangeNotifySuspendResume(false.into(), root.as_ptr().cast(), true.into(), 0)
        }
        .as_bool()
    })
}
