//! The worker's limits on Unix, set between fork and exec.

use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::process::{Command, ExitStatus};

use signex_notebook::cell::CellError;

use crate::CellLimits;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
type Resource = libc::__rlimit_resource_t;
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
type Resource = libc::c_int;

pub(super) fn prepare(command: &mut Command, limits: &CellLimits, seconds: u32) {
    command.process_group(0);
    // `rlim_t` is a 64-bit count on every platform the runtime ships for.
    let memory = limits.memory_bytes as libc::rlim_t;
    // CPU time backs the wall-clock limit the app keeps: one second more.
    let cpu = libc::rlim_t::from(seconds.saturating_add(1));
    let file = CellLimits::FILE_BYTES as libc::rlim_t;
    // SAFETY: the closure runs in the child between fork and exec and only
    // calls setrlimit, signal and prctl, which are async-signal-safe, and
    // reads errno; it allocates nothing.
    unsafe {
        command.pre_exec(move || {
            set_limit(libc::RLIMIT_CORE, 0)?;
            set_limit(libc::RLIMIT_CPU, cpu)?;
            // No file past the cap: a write past it fails with EFBIG (an
            // OSError in the cell) rather than the SIGXFSZ that would kill
            // the worker; an ignored signal stays ignored across exec.
            set_limit(libc::RLIMIT_FSIZE, file)?;
            libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
            // No second process and no thread: fork, posix_spawn and
            // threads fail with EAGAIN inside the worker.
            set_limit(libc::RLIMIT_NPROC, 0)?;
            set_memory(memory)?;
            die_with_parent()
        });
    }
}

fn set_limit(resource: Resource, value: libc::rlim_t) -> std::io::Result<()> {
    let limit = libc::rlimit {
        rlim_cur: value,
        rlim_max: value,
    };
    // SAFETY: setrlimit reads the struct it is handed.
    if unsafe { libc::setrlimit(resource, &limit) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// The address-space cap. macOS takes it and does not hold a process to
/// it, so a failure there is not fatal; elsewhere it is.
fn set_memory(memory: libc::rlim_t) -> std::io::Result<()> {
    let set = set_limit(libc::RLIMIT_AS, memory);
    if cfg!(target_os = "macos") {
        return Ok(());
    }
    set
}

#[cfg(target_os = "linux")]
fn die_with_parent() -> std::io::Result<()> {
    // SAFETY: prctl with PR_SET_PDEATHSIG takes the signal as its only
    // argument.
    if unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "linux"))]
fn die_with_parent() -> std::io::Result<()> {
    Ok(())
}

/// Kill the worker's whole process group.
pub(super) fn kill_group(group: u32) {
    let Ok(group) = libc::pid_t::try_from(group) else {
        return;
    };
    // SAFETY: killpg only sends a signal, to the group the worker was
    // started in (`process_group(0)`). A group already gone is ESRCH.
    unsafe {
        libc::killpg(group, libc::SIGKILL);
    }
}

/// A worker killed by the CPU-time cap ran past its time; one killed for
/// memory (the kernel's out-of-memory kill, or an abort on a failed
/// allocation) went past its memory cap.
pub(crate) fn limit_error(status: ExitStatus, limits: &CellLimits) -> Option<CellError> {
    match status.signal()? {
        libc::SIGXCPU => Some(CellError::TimedOut {
            seconds: limits.cell_seconds,
        }),
        libc::SIGKILL | libc::SIGSEGV | libc::SIGABRT | libc::SIGBUS => Some(CellError::Raised {
            line: None,
            kind: "MemoryError".into(),
            message: format!(
                "the cell went past its memory limit of {} MiB, or the worker crashed",
                limits.memory_bytes >> 20
            ),
        }),
        _ => None,
    }
}
