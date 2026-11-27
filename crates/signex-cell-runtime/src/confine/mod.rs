//! The OS layer around a worker, on top of the audit hook (DECISIONS
//! 2026-11-27, Q60): what each platform does is in
//! `docs/NOTEBOOK_CELLS.md`, "Security boundary". In short:
//!
//! - Unix: its own process group, killed whole; no second process
//!   (`RLIMIT_NPROC` 0), a CPU-time and an address-space cap, no core file;
//!   on Linux it dies with the app (`PR_SET_PDEATHSIG`). Inside the worker,
//!   Linux adds Landlock (files) and seccomp (no `execve`, no network
//!   socket).
//! - Windows: a Job object, one process, a memory cap, killed with the job.

use std::process::{Child, Command, ExitStatus};

use signex_notebook::cell::CellError;

use crate::CellLimits;

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

/// What holds a started worker: its process group or its job. Dropping it
/// kills what is left (Windows), and [`Guard::kill`] kills it now.
pub(crate) struct Guard {
    #[cfg(unix)]
    group: u32,
    #[cfg(windows)]
    job: windows::Job,
}

/// Set the limits on `command` before it starts; `seconds` is the cell's
/// time limit, which the CPU-time cap backs up.
pub(crate) fn prepare(command: &mut Command, limits: &CellLimits, seconds: u32) {
    #[cfg(unix)]
    unix::prepare(command, limits, seconds);
    #[cfg(not(unix))]
    let _unused = (command, limits, seconds);
}

/// Put the started `child` under its guard; an error means it is not
/// confined and must not run.
pub(crate) fn attach(child: &Child, limits: &CellLimits) -> std::io::Result<Guard> {
    #[cfg(unix)]
    {
        let _unused = limits;
        Ok(Guard { group: child.id() })
    }
    #[cfg(windows)]
    {
        let job = windows::Job::create(limits)?;
        job.assign(child)?;
        Ok(Guard { job })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _unused = (child, limits);
        Err(std::io::Error::other(
            "notebook cells run only where the worker can be confined",
        ))
    }
}

impl Guard {
    /// Kill the worker and everything it may have left.
    pub(crate) fn kill(&self) {
        #[cfg(unix)]
        unix::kill_group(self.group);
        #[cfg(windows)]
        self.job.kill();
    }
}

/// The cell error a worker that ended with no answer stands for, when an
/// OS limit ended it.
pub(crate) fn limit_error(status: ExitStatus, limits: &CellLimits) -> Option<CellError> {
    #[cfg(unix)]
    return unix::limit_error(status, limits);
    #[cfg(windows)]
    return windows::limit_error(status, limits);
    #[cfg(not(any(unix, windows)))]
    {
        let _unused = (status, limits);
        None
    }
}
