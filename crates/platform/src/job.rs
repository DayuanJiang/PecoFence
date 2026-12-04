//! A Windows job object that ends every process in it when it is closed: a script fence's run
//! takes the programs its script started with it (they would otherwise keep running and hold
//! the output pipes open).

use crate::bindings::*;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

#[link(name = "kernel32")]
unsafe extern "system" {
    // Not in the generated bindings.
    fn TerminateJobObject(job: HANDLE, exit_code: u32) -> windows_core::BOOL;
    fn IsProcessInJob(
        process: HANDLE,
        job: HANDLE,
        member: *mut windows_core::BOOL,
    ) -> windows_core::BOOL;
    fn QueryInformationJobObject(
        job: HANDLE,
        class: i32,
        info: *mut core::ffi::c_void,
        len: u32,
        returned: *mut u32,
    ) -> windows_core::BOOL;
}

/// JOBOBJECT_BASIC_ACCOUNTING_INFORMATION (class 1): only `active_processes` is read.
#[repr(C)]
#[derive(Default)]
struct JobAccounting {
    times: [i64; 4],
    page_faults: u32,
    total_processes: u32,
    active_processes: u32,
    terminated_processes: u32,
}

/// Every process assigned to it ends when it is dropped (or at [`Self::terminate`]).
pub struct KillOnCloseJob(HANDLE);

impl KillOnCloseJob {
    /// Start hidden and assign the process before any of its code can create children.
    pub fn spawn_hidden(
        &self,
        command: &mut std::process::Command,
    ) -> std::io::Result<std::process::Child> {
        use std::os::windows::{io::AsRawHandle, process::CommandExt};
        windows_core::link!("ntdll.dll" "system" fn NtResumeProcess(process: HANDLE) -> i32);
        const CREATE_SUSPENDED: u32 = 4;
        let mut child = command
            .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW as u32)
            .spawn()?;
        let result = if self.assign(&child) {
            // SAFETY: this is the live handle of our newly created, suspended child.
            let status = unsafe { NtResumeProcess(HANDLE(child.as_raw_handle())) };
            if status >= 0 {
                return Ok(child);
            }
            std::io::Error::other(format!("resuming child failed (NTSTATUS {status:#x})"))
        } else {
            std::io::Error::last_os_error()
        };
        let _ = child.kill();
        let _ = child.wait();
        Err(result)
    }

    /// None when Windows refuses a job object.
    pub fn new() -> Option<Self> {
        Self::with_memory_limit(0)
    }

    /// Zero leaves commit unrestricted, as for ordinary script fences.
    pub fn with_memory_limit(bytes: usize) -> Option<Self> {
        // SAFETY: plain FFI; the info struct outlives the call and its size is passed.
        unsafe {
            let job = CreateJobObjectW(None, windows_core::PCWSTR::null());
            if job.0.is_null() {
                return None;
            }
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE as _;
            if bytes != 0 {
                const JOB_OBJECT_LIMIT_JOB_MEMORY: u32 = 0x0200;
                info.JobMemoryLimit = bytes;
                info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
            }
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if !ok.as_bool() {
                let _ = CloseHandle(job);
                return None;
            }
            Some(Self(job))
        }
    }

    /// Puts `child` (and what it starts from now on) in the job.
    pub fn assign(&self, child: &std::process::Child) -> bool {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: the child's process handle stays open while `child` lives.
        unsafe { AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle())).as_bool() }
    }

    /// A process of the job still runs (also the answer when Windows does not say).
    pub fn has_processes(&self) -> bool {
        self.active_processes() != Some(0)
    }

    fn active_processes(&self) -> Option<u32> {
        let mut info = JobAccounting::default();
        // SAFETY: our own job handle; the struct outlives the call and its size is passed.
        let ok = unsafe {
            QueryInformationJobObject(
                self.0,
                1,
                (&mut info as *mut JobAccounting).cast(),
                size_of::<JobAccounting>() as u32,
                std::ptr::null_mut(),
            )
        };
        ok.as_bool().then_some(info.active_processes)
    }

    /// Ends every process in the job now.
    pub fn terminate(&self) {
        // SAFETY: our own job handle.
        unsafe {
            let _ = TerminateJobObject(self.0, 1);
        }
    }

    /// Seal the job before taking the snapshot so descendants cannot start between
    /// enumerating their handles and terminating the job.
    fn stopping_members(&self) -> io::Result<Vec<OwnedHandle>> {
        const JOB_OBJECT_LIMIT_ACTIVE_PROCESS: u32 = 8;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // SAFETY: the same sized and aligned structure is used for both calls.
        unsafe {
            QueryInformationJobObject(
                self.0,
                JobObjectExtendedLimitInformation,
                (&mut limits as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limits) as u32,
                std::ptr::null_mut(),
            )
            .ok()?;
            limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            limits.BasicLimitInformation.ActiveProcessLimit = 0;
            SetInformationJobObject(
                self.0,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limits) as u32,
            )
            .ok()?;
        }

        // JOBOBJECT_BASIC_PROCESS_ID_LIST starts with two DWORD counts, followed by
        // pointer-sized process IDs. Processes may exit while the list is being read.
        const HEADER: usize = size_of::<[u32; 2]>() / size_of::<usize>();
        const JOB_OBJECT_BASIC_PROCESS_ID_LIST: i32 = 3;
        let mut list = vec![0usize; HEADER + 16];
        let ids = loop {
            let bytes = u32::try_from(size_of_val(list.as_slice()))
                .map_err(|_| io::Error::other("job process list is too large"))?;
            // SAFETY: list is pointer-aligned and has room for the header and IDs.
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0,
                    JOB_OBJECT_BASIC_PROCESS_ID_LIST,
                    list.as_mut_ptr().cast(),
                    bytes,
                    std::ptr::null_mut(),
                )
            };
            // SAFETY: the buffer always contains at least two initialized DWORDs.
            let [assigned, copied] = unsafe { list.as_ptr().cast::<[u32; 2]>().read() };
            if ok.as_bool() && assigned == copied {
                break &list[HEADER..HEADER + copied as usize];
            }
            if !ok.as_bool() {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(234) {
                    // ERROR_MORE_DATA
                    return Err(error);
                }
            }
            list.resize((HEADER + assigned as usize).max(list.len() * 2), 0);
        };
        let mut members = Vec::with_capacity(ids.len());
        const SYNCHRONIZE: u32 = 0x0010_0000;
        for &id in ids {
            // SAFETY: OpenProcess returns an owned handle; verify membership in case
            // the original process exited and its ID was reused before OpenProcess.
            unsafe {
                let handle = OpenProcess(
                    SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION as u32,
                    false,
                    id as u32,
                );
                if handle.0.is_null() {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() == Some(87) {
                        // ERROR_INVALID_PARAMETER: PID is gone
                        continue;
                    }
                    return Err(error);
                }
                let process = OwnedHandle::from_raw_handle(handle.0);
                let mut member = windows_core::BOOL::default();
                IsProcessInJob(handle, self.0, &mut member).ok()?;
                if member.as_bool() {
                    members.push(process);
                }
            }
        }
        Ok(members)
    }

    /// Wait on the processes themselves so a stopped worker can immediately reopen
    /// files held by any descendant. A zero job accounting count is not an exit wait.
    pub fn terminate_and_wait(&self) -> io::Result<()> {
        let members = self.stopping_members();
        // Always request termination, even if the snapshot failed.
        unsafe { TerminateJobObject(self.0, 1).ok()? };
        for member in members? {
            // SAFETY: member owns this process handle with SYNCHRONIZE access.
            if unsafe { WaitForSingleObject(HANDLE(member.as_raw_handle()), INFINITE) }
                != WAIT_OBJECT_0 as u32
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

impl Drop for KillOnCloseJob {
    fn drop(&mut self) {
        // SAFETY: we own the handle; closing it ends the processes still in the job.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// SAFETY: a job handle may be used and closed from any thread.
unsafe impl Send for KillOnCloseJob {}
