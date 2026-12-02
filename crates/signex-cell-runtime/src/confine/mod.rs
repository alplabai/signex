//! The OS layer around a worker, on top of the audit hook (DECISIONS
//! 2026-11-27, Q60): what each platform does is in
//! `docs/NOTEBOOK_CELLS.md`, "Security boundary". In short:
//!
//! - Unix: its own process group, killed whole; a CPU-time, an
//!   address-space, a file-size and an open-file cap, no core file; on
//!   Linux it dies with the app (`PR_SET_PDEATHSIG`). No second process:
//!   on Linux the worker's seccomp filter (fork, vfork, clone without
//!   `CLONE_THREAD`), since `RLIMIT_NPROC` counts threads there; elsewhere
//!   `RLIMIT_NPROC` 0. Inside the worker, Linux adds Landlock (files) and
//!   seccomp (no `execve`, socket, io_uring, signal to another process).
//! - Windows: an AppContainer of the project's with no capability (no
//!   network), granted the folders of its [`container`] policy, no child
//!   process; started suspended, its token checked, then put in a Job
//!   object: one process, a memory cap, no desktop or clipboard, killed
//!   with the job (#3215).
//!
//! Cells run where the OS confinement is proven by the escape tests
//! ([`cells_run_here`]): Linux.

use std::io::{Read, Write};
use std::path::Path;
#[cfg(not(windows))]
use std::process::Child;
use std::process::{Command, ExitStatus};
use std::time::Duration;

use signex_notebook::cell::WorkerProblem;

use crate::CellLimits;

/// Whether cells run on this platform: only where the OS confines the
/// worker's files and network as well as the audit hook does, and the
/// escape tests prove it on a runner of that platform: Linux (Landlock and
/// seccomp). Windows has its AppContainer (#3215) but no escape-test run
/// on Windows yet, and macOS no Seatbelt profile; there the hook would be
/// the only proven wall, and a cell with raw memory (NumPy) can turn it
/// off (Caner, 2026-11-27). The one switch: the app, the CLI export and
/// the runner all ask this.
pub fn cells_run_here() -> bool {
    cells_run_on(std::env::consts::OS)
}

/// [`cells_run_here`] for the platform `os` names (`std::env::consts::OS`).
pub fn cells_run_on(os: &str) -> bool {
    os == "linux"
}

#[cfg(windows)]
mod appcontainer;
#[cfg(windows)]
mod command_line;
#[cfg(any(windows, test))]
mod container;
#[cfg(windows)]
mod grants;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub(crate) use unix::limit_error;
#[cfg(windows)]
pub(crate) use windows::limit_error;

/// A started worker: the app's ends of its pipes, and its process.
pub(crate) struct Worker {
    pub(crate) stdin: Option<Box<dyn Write + Send>>,
    pub(crate) stdout: Option<Box<dyn Read + Send>>,
    pub(crate) stderr: Option<Box<dyn Read + Send>>,
    #[cfg(not(windows))]
    process: Child,
    #[cfg(windows)]
    process: appcontainer::Process,
}

impl Worker {
    /// Whether the worker has ended, without waiting; when it has, its
    /// status and the CPU it used (zero where the OS does not say).
    pub(crate) fn try_wait(&mut self) -> std::io::Result<Option<(ExitStatus, Duration)>> {
        #[cfg(unix)]
        return unix::try_wait(&mut self.process);
        #[cfg(windows)]
        return self.process.try_wait();
        #[cfg(not(any(unix, windows)))]
        return Ok(self
            .process
            .try_wait()?
            .map(|status| (status, Duration::ZERO)));
    }

    /// Kill the worker and reap it; one already gone is fine.
    pub(crate) fn kill_and_wait(&mut self) {
        #[cfg(not(windows))]
        {
            let _gone = self.process.kill();
            let _reaped = self.process.wait();
        }
        #[cfg(windows)]
        self.process.kill_and_wait();
    }
}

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

/// Start the worker `command` confined, for a cell of `project` that may
/// read `read_only` (resolved, the runtime among them) and starts in the
/// app's empty `start` folder. An error: it did not start, or is not
/// confined and has been killed.
#[cfg(not(windows))]
pub(crate) fn start(
    command: &mut Command,
    limits: &CellLimits,
    _project: &Path,
    _read_only: &[String],
    _start: &Path,
) -> Result<(Worker, Guard), WorkerProblem> {
    let mut child = command
        .spawn()
        .map_err(|error| WorkerProblem::DidNotStart {
            why: error.to_string(),
        })?;
    let guard = match attach(&child, limits) {
        Ok(guard) => guard,
        Err(error) => {
            let _gone = child.kill();
            let _reaped = child.wait();
            return Err(WorkerProblem::NotConfined {
                why: error.to_string(),
            });
        }
    };
    let worker = Worker {
        stdin: child
            .stdin
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Write + Send>),
        stdout: child
            .stdout
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
        stderr: child
            .stderr
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
        process: child,
    };
    Ok((worker, guard))
}

/// Start the worker `command` in the project's AppContainer and its job.
#[cfg(windows)]
pub(crate) fn start(
    command: &mut Command,
    limits: &CellLimits,
    project: &Path,
    read_only: &[String],
    start: &Path,
) -> Result<(Worker, Guard), WorkerProblem> {
    appcontainer::start(command, limits, project, read_only, start)
}

/// Put the started `child` under its guard; an error means it is not
/// confined and must not run.
#[cfg(unix)]
fn attach(child: &Child, _limits: &CellLimits) -> std::io::Result<Guard> {
    Ok(Guard { group: child.id() })
}

/// Nowhere else can a worker be confined, so none runs.
#[cfg(not(any(unix, windows)))]
fn attach(_child: &Child, _limits: &CellLimits) -> std::io::Result<Guard> {
    Err(std::io::Error::other(
        "notebook cells run only where the worker can be confined",
    ))
}

/// No OS limit names a reason a worker ended here.
#[cfg(not(any(unix, windows)))]
pub(crate) fn limit_error(
    _status: std::process::ExitStatus,
    _limits: &CellLimits,
    _seconds: u32,
    _ran: std::time::Duration,
    _cpu: std::time::Duration,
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
