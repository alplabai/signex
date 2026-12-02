//! The worker's Job object on Windows: one process, a memory cap, killed
//! with the job. The AppContainer around it: `appcontainer.rs`.

use std::os::windows::io::RawHandle;
use std::process::ExitStatus;

use signex_notebook::cell::{CellError, WorkerProblem};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};

use crate::CellLimits;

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
