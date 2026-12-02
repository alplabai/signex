//! The worker's Job object on Windows: one process, a memory cap, no use
//! of the desktop or clipboard, killed with the job. The AppContainer
//! around it: `appcontainer.rs`.

use std::os::windows::io::RawHandle;
use std::process::ExitStatus;

use signex_notebook::cell::{CellError, WorkerProblem};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOB_OBJECT_UILIMIT_DESKTOP,
    JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS,
    JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_READCLIPBOARD,
    JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
    JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject,
};

use crate::CellLimits;

/// What the worker may not do with the desktop it shares with the person:
/// use a window or other USER handle outside its job, read or write the
/// clipboard, the global atoms, the system and display settings, switch
/// desktops or log off. Whether this also stops reading the screen is for
/// the Windows escape run to show (`docs/NOTEBOOK_CELLS.md`).
pub(super) const UI_LIMITS: u32 = JOB_OBJECT_UILIMIT_HANDLES
    | JOB_OBJECT_UILIMIT_READCLIPBOARD
    | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
    | JOB_OBJECT_UILIMIT_GLOBALATOMS
    | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
    | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
    | JOB_OBJECT_UILIMIT_DESKTOP
    | JOB_OBJECT_UILIMIT_EXITWINDOWS;

/// The exit code of a process the job's memory cap stopped
/// (`STATUS_NO_MEMORY`) or that ran out of commit (`STATUS_COMMITMENT_LIMIT`).
const OUT_OF_MEMORY: [u32; 2] = [0xC000_0017, 0xC000_012D];

/// A Job object; closing it kills every process in it.
pub(super) struct Job(HANDLE);

// SAFETY: a job handle may be used and closed from any thread.
unsafe impl Send for Job {}
// SAFETY: as above; every call on it is a thread-safe kernel call.
unsafe impl Sync for Job {}

impl Job {
    pub(super) fn create(limits: &CellLimits) -> std::io::Result<Job> {
        // SAFETY: null attributes and a null name make an unnamed job with
        // the default security.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let job = Job(handle);
        // SAFETY: the struct is plain data; all-zero is "no limit".
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_PROCESS_MEMORY
            | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        info.BasicLimitInformation.ActiveProcessLimit = 1;
        info.ProcessMemoryLimit = usize::try_from(limits.memory_bytes).unwrap_or(usize::MAX);
        let size = u32::try_from(std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
            .unwrap_or(u32::MAX);
        // SAFETY: `info` is the struct the class names and lives across the
        // call.
        let set = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size,
            )
        };
        if set == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: UI_LIMITS,
        };
        let size = u32::try_from(std::mem::size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>())
            .unwrap_or(u32::MAX);
        // SAFETY: `ui` is the struct the class names and lives across the
        // call.
        let set = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectBasicUIRestrictions,
                (&raw const ui).cast(),
                size,
            )
        };
        if set == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(job)
    }

    /// Put the worker `process` (suspended: it has run nothing yet) in the
    /// job.
    pub(super) fn assign(&self, process: RawHandle) -> std::io::Result<()> {
        // SAFETY: both handles are open: the job is ours, the process
        // unreaped.
        let assigned = unsafe { AssignProcessToJobObject(self.0, process) };
        if assigned == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn kill(&self) {
        // SAFETY: the job handle is open until drop. A job already empty
        // is not an error worth reporting.
        unsafe {
            TerminateJobObject(self.0, 1);
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// A worker the job's memory cap stopped went past its memory limit.
pub(crate) fn limit_error(
    status: ExitStatus,
    limits: &CellLimits,
    _seconds: u32,
    _ran: std::time::Duration,
    _cpu: std::time::Duration,
) -> Option<CellError> {
    let code = u32::from_ne_bytes(status.code()?.to_ne_bytes());
    OUT_OF_MEMORY.contains(&code).then_some(CellError::Worker {
        problem: WorkerProblem::MemoryCap {
            mib: limits.memory_bytes >> 20,
        },
    })
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::JobObjects::QueryInformationJobObject;

    use super::*;

    /// Review of #3215, item 2: the job the worker runs in holds every
    /// desktop and clipboard limit, read back from the system.
    #[test]
    fn the_job_shuts_the_desktop_and_clipboard() {
        let job = Job::create(&CellLimits::DEFAULT).unwrap();
        let mut ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: 0,
        };
        let size = u32::try_from(std::mem::size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>()).unwrap();
        // SAFETY: the job is open; `ui` is the struct the class names.
        let read = unsafe {
            QueryInformationJobObject(
                job.0,
                JobObjectBasicUIRestrictions,
                (&raw mut ui).cast(),
                size,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(read, 0, "{}", std::io::Error::last_os_error());
        assert_eq!(ui.UIRestrictionsClass, UI_LIMITS);
        for limit in [
            JOB_OBJECT_UILIMIT_HANDLES,
            JOB_OBJECT_UILIMIT_READCLIPBOARD,
            JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
            JOB_OBJECT_UILIMIT_DESKTOP,
        ] {
            assert_ne!(UI_LIMITS & limit, 0, "{limit:#x}");
        }
    }
}
