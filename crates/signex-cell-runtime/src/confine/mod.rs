//! The OS layer around a worker, on top of the audit hook (DECISIONS
//! 2026-11-27, Q60): what each platform does is in
//! `docs/NOTEBOOK_CELLS.md`, "Security boundary". In short:
//!
//! - Unix: its own process group, killed whole; no second process
//!   (`RLIMIT_NPROC` 0), a CPU-time, an address-space and a file-size cap,
//!   no core file; on Linux it dies with the app (`PR_SET_PDEATHSIG`).
//!   Inside the worker, Linux adds Landlock (files) and seccomp (no
//!   `execve`, no network socket, no io_uring).
//! - Windows: a Job object, one process, a memory cap, killed with the job.
//!
//! Only Linux confines files and network in the OS, so only there do cells
//! run ([`cells_run_here`]).

use std::process::{Child, Command};

use crate::CellLimits;

/// Whether cells run on this platform: only where the OS confines the
/// worker's files and network as well as the audit hook does, which is
/// Linux (Landlock and seccomp). On Windows and macOS the hook is the only
/// file and network wall, and a cell with raw memory (NumPy) can turn it
/// off, so cells do not run there until AppContainer/LPAC and Seatbelt
/// confinement land (Caner, 2026-11-27; #3215). The one switch: the app,
/// the CLI export and the runner all ask this.
pub fn cells_run_here() -> bool {
    cells_run_on(std::env::consts::OS)
}

/// [`cells_run_here`] for the platform `os` names (`std::env::consts::OS`).
pub fn cells_run_on(os: &str) -> bool {
    os == "linux"
}

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub(crate) use unix::limit_error;
#[cfg(windows)]
pub(crate) use windows::limit_error;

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
#[cfg(unix)]
pub(crate) fn attach(child: &Child, _limits: &CellLimits) -> std::io::Result<Guard> {
    Ok(Guard { group: child.id() })
}

/// Put the started `child` under its guard; an error means it is not
/// confined and must not run.
#[cfg(windows)]
pub(crate) fn attach(child: &Child, limits: &CellLimits) -> std::io::Result<Guard> {
    let job = windows::Job::create(limits)?;
    job.assign(child)?;
    Ok(Guard { job })
}

/// Nowhere else can a worker be confined, so none runs.
#[cfg(not(any(unix, windows)))]
pub(crate) fn attach(_child: &Child, _limits: &CellLimits) -> std::io::Result<Guard> {
    Err(std::io::Error::other(
        "notebook cells run only where the worker can be confined",
    ))
}

/// No OS limit names a reason a worker ended here.
#[cfg(not(any(unix, windows)))]
pub(crate) fn limit_error(
    _status: std::process::ExitStatus,
    _limits: &CellLimits,
) -> Option<signex_notebook::cell::CellError> {
    None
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
