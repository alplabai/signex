//! The worker's limits on Unix, set between fork and exec.

use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::process::{Child, Command, ExitStatus};
use std::time::Duration;

use signex_notebook::cell::{CellError, WorkerProblem};

use crate::CellLimits;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
type Resource = libc::__rlimit_resource_t;
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
type Resource = libc::c_int;

/// The CPU seconds the start-up may use on top of the cell's.
const START_UP_CPU_SECONDS: u32 = 60;

pub(super) fn prepare(command: &mut Command, limits: &CellLimits, seconds: u32) {
    command.process_group(0);
    // `rlim_t` is a 64-bit count on every platform the runtime ships for.
    let memory = limits.memory_bytes as libc::rlim_t;
    // CPU time backs the wall-clock limit the app keeps: one second more,
    // and room for the start-up (a first font-cache build), which the
    // worker takes back when the sandbox closes: from then the cell has its
    // own seconds (review 4, minor 5).
    let cpu = libc::rlim_t::from(
        seconds
            .saturating_add(1)
            .saturating_add(START_UP_CPU_SECONDS),
    );
    let file = CellLimits::FILE_BYTES as libc::rlim_t;
    let open_files = CellLimits::OPEN_FILES as libc::rlim_t;
    // SAFETY: the closure runs in the child between fork and exec and only
    // calls setrlimit, signal, fcntl, close_range and prctl, which are
    // async-signal-safe, and reads errno; it allocates nothing.
    unsafe {
        command.pre_exec(move || {
            // No descriptor of the app's reaches the worker but its three
            // pipes (a leaked socket would pass the socket rule).
            close_inherited();
            set_limit(libc::RLIMIT_NOFILE, open_files)?;
            set_limit(libc::RLIMIT_CORE, 0)?;
            // The soft cap sends SIGXCPU (a time-out); the hard cap one
            // second later is the kernel's SIGKILL, so the soft one names
            // the reason first (review 3, minor 4).
            set_limits(libc::RLIMIT_CPU, cpu, cpu.saturating_add(1))?;
            // No file past the cap: a write past it fails with EFBIG (an
            // OSError in the cell) rather than the SIGXFSZ that would kill
            // the worker; an ignored signal stays ignored across exec.
            set_limit(libc::RLIMIT_FSIZE, file)?;
            libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
            no_second_process()?;
            set_memory(memory)?;
            die_with_parent()
        });
    }
}

/// The highest descriptor the fallback walk marks.
const HIGHEST_FD: libc::c_int = 4096;

/// Mark every descriptor from 3 up close-on-exec, so only stdin, stdout
/// and stderr reach the worker (security review 2, minor 7). Marking, not
/// closing, keeps the standard library's own exec-error pipe working.
fn close_inherited() {
    #[cfg(target_os = "linux")]
    {
        const CLOSE_RANGE_CLOEXEC: libc::c_uint = 1 << 2;
        // SAFETY: close_range only changes flags on descriptors of this
        // process.
        let marked = unsafe {
            libc::syscall(
                libc::SYS_close_range,
                3_u32,
                libc::c_uint::MAX,
                CLOSE_RANGE_CLOEXEC,
            )
        };
        if marked == 0 {
            return;
        }
    }
    for fd in 3..HIGHEST_FD {
        // SAFETY: fcntl on a descriptor that is not open fails with EBADF
        // and changes nothing.
        unsafe {
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
        }
    }
}

/// No second process. On Linux `RLIMIT_NPROC` counts threads too, so 0
/// would stop Python's own threads (Matplotlib's font-cache timer, a
/// cell's `threading`); there the worker's seccomp filter refuses every
/// new process instead (`fork`, `vfork`, `clone` without `CLONE_THREAD`;
/// `clone3` answers "not there", so threads use `clone`), and a thread
/// inherits Landlock and seccomp. Elsewhere `RLIMIT_NPROC` 0 holds, as
/// cells do not run there yet (#3215).
#[cfg(target_os = "linux")]
fn no_second_process() -> std::io::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn no_second_process() -> std::io::Result<()> {
    set_limit(libc::RLIMIT_NPROC, 0)
}

fn set_limit(resource: Resource, value: libc::rlim_t) -> std::io::Result<()> {
    set_limits(resource, value, value)
}

fn set_limits(resource: Resource, soft: libc::rlim_t, hard: libc::rlim_t) -> std::io::Result<()> {
    let limit = libc::rlimit {
        rlim_cur: soft,
        rlim_max: hard,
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

/// A worker killed by the CPU-time cap ran past its time; one the kernel
/// killed (`SIGKILL`: the out-of-memory kill; the worker cannot send itself
/// one, seccomp refuses `kill`) went past its memory cap; one that died of
/// a fault or an abort crashed, and says so (security review 2, minor 15).
/// `seconds` is the time the cell had (its own, or what was left of the
/// run's) and `ran` how long the worker ran: a `SIGKILL` once that time
/// was up is the CPU cap's hard limit (a cell that ignored `SIGXCPU`), not
/// the memory cap (review 4, minor 5). So is one once the worker's `cpu`
/// (user and system, all threads) reached the cell's seconds: threads
/// spend CPU faster than the wall clock runs, and the CPU hard limit is
/// never below those seconds (review 5, minor 1).
pub(crate) fn limit_error(
    status: ExitStatus,
    limits: &CellLimits,
    seconds: u32,
    ran: Duration,
    cpu: Duration,
) -> Option<CellError> {
    let timed_out = Some(CellError::TimedOut { seconds });
    let time_up = ran.as_secs().max(cpu.as_secs()) >= u64::from(seconds);
    match status.signal()? {
        libc::SIGXCPU => timed_out,
        libc::SIGKILL if time_up => timed_out,
        libc::SIGKILL => Some(CellError::Worker {
            problem: WorkerProblem::MemoryCap {
                mib: limits.memory_bytes >> 20,
            },
        }),
        signal @ (libc::SIGSEGV | libc::SIGABRT | libc::SIGBUS | libc::SIGILL) => {
            Some(CellError::Worker {
                problem: WorkerProblem::Crashed { signal },
            })
        }
        _ => None,
    }
}

/// Whether the worker has ended, without waiting; when it has, its status
/// and the CPU it used (user and system), from `wait4`, which reaps it.
pub(crate) fn try_wait(child: &mut Child) -> std::io::Result<Option<(ExitStatus, Duration)>> {
    let pid = libc::pid_t::try_from(child.id()).map_err(std::io::Error::other)?;
    let mut status = 0;
    // SAFETY: wait4 fills the status and the usage it is handed; the pid
    // is our own child's, not reaped before (the loop stops once it is).
    let (reaped, usage) = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        let reaped = libc::wait4(pid, &raw mut status, libc::WNOHANG, &raw mut usage);
        (reaped, usage)
    };
    match reaped {
        0 => Ok(None),
        -1 => {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                Ok(None)
            } else {
                Err(error)
            }
        }
        _ => {
            let cpu = duration(usage.ru_utime).saturating_add(duration(usage.ru_stime));
            Ok(Some((ExitStatus::from_raw(status), cpu)))
        }
    }
}

fn duration(time: libc::timeval) -> Duration {
    let seconds = u64::try_from(time.tv_sec).unwrap_or(0);
    let micros = u64::try_from(time.tv_usec).unwrap_or(0);
    Duration::from_secs(seconds).saturating_add(Duration::from_micros(micros))
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt as _;

    use super::*;

    /// Minor 15: a crash is not reported as the memory cap.
    #[test]
    fn a_crash_is_named_a_crash_and_a_kill_the_memory_cap() {
        let limits = CellLimits::DEFAULT;
        let early = std::time::Duration::from_secs(1);
        let by = |signal: i32| limit_error(ExitStatus::from_raw(signal), &limits, 10, early, early);
        assert!(matches!(
            by(libc::SIGSEGV),
            Some(CellError::Worker {
                problem: WorkerProblem::Crashed {
                    signal: libc::SIGSEGV
                }
            })
        ));
        assert_eq!(
            by(libc::SIGKILL),
            Some(CellError::Worker {
                problem: WorkerProblem::MemoryCap { mib: 1024 }
            })
        );
        assert!(matches!(
            by(libc::SIGXCPU),
            Some(CellError::TimedOut { .. })
        ));
        assert_eq!(by(libc::SIGTERM), None);
    }

    /// Review 4, minor 5: the time-out names the time the cell had (here a
    /// run's last 3 s), and a kill once that time was up is the CPU cap's,
    /// not the memory cap.
    #[test]
    fn a_kill_after_the_time_is_up_is_a_time_out_of_the_time_the_cell_had() {
        let limits = CellLimits::DEFAULT;
        let late = std::time::Duration::from_secs(4);
        let kill = ExitStatus::from_raw(libc::SIGKILL);
        assert_eq!(
            limit_error(kill, &limits, 3, late, late),
            Some(CellError::TimedOut { seconds: 3 })
        );
        let xcpu = ExitStatus::from_raw(libc::SIGXCPU);
        assert_eq!(
            limit_error(xcpu, &limits, 3, late, late),
            Some(CellError::TimedOut { seconds: 3 })
        );
    }

    /// Review 5, minor 1: threads spent the cell's CPU seconds before the
    /// wall clock ran them out; the CPU cap's kill is a time-out, and a
    /// kill with CPU and wall time left is still the memory cap.
    #[test]
    fn a_kill_once_the_cpu_seconds_are_spent_is_a_time_out() {
        let limits = CellLimits::DEFAULT;
        let wall = std::time::Duration::from_secs(2);
        let cpu = std::time::Duration::from_secs(11);
        let kill = ExitStatus::from_raw(libc::SIGKILL);
        assert_eq!(
            limit_error(kill, &limits, 10, wall, cpu),
            Some(CellError::TimedOut { seconds: 10 })
        );
        assert_eq!(
            limit_error(kill, &limits, 10, wall, wall),
            Some(CellError::Worker {
                problem: WorkerProblem::MemoryCap { mib: 1024 }
            })
        );
    }

    /// `try_wait` reaps an ended child once, with the CPU it spent.
    #[test]
    fn try_wait_reports_the_cpu_an_ended_child_spent() {
        #[allow(
            clippy::disallowed_methods,
            reason = "a test child that spends CPU, not a viewer"
        )]
        let mut child = Command::new("/bin/sh")
            .args([
                "-c",
                "i=0; while [ $i -lt 200000 ]; do i=$((i+1)); done; kill -9 $$",
            ])
            .spawn()
            .expect("sh starts");
        let ended = loop {
            if let Some(ended) = try_wait(&mut child).expect("wait4") {
                break ended;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(ended.0.signal(), Some(libc::SIGKILL));
        assert!(ended.1 > Duration::ZERO, "it spent CPU: {:?}", ended.1);
    }

    /// Minor 7: a descriptor the app holds open without close-on-exec does
    /// not reach the worker, and the worker holds at most
    /// [`CellLimits::OPEN_FILES`].
    #[cfg(target_os = "linux")]
    #[test]
    fn no_descriptor_of_the_app_reaches_the_worker() {
        let file = std::fs::File::open("/proc/self/status").unwrap();
        // A number no descriptor the shell opens would take. SAFETY: dup2
        // makes a new descriptor without close-on-exec.
        let leaked = unsafe { libc::dup2(std::os::fd::AsRawFd::as_raw_fd(&file), 777) };
        assert_eq!(leaked, 777);
        // Shell built-ins only: the worker's limits allow no second process.
        #[allow(
            clippy::disallowed_methods,
            reason = "the test runs a shell under the worker's limits to list its descriptors"
        )]
        let mut command = Command::new("/bin/sh");
        command.args([
            "-c",
            "for f in /proc/self/fd/*; do echo \"${f##*/}\"; done; ulimit -n",
        ]);
        prepare(&mut command, &CellLimits::DEFAULT, 5);
        let output = command.output().unwrap();
        // SAFETY: the descriptor is ours and closed once.
        unsafe { libc::close(leaked) };
        let text = String::from_utf8_lossy(&output.stdout);
        let mut lines: Vec<&str> = text.lines().collect();
        let limit = lines.pop().unwrap_or_default();
        assert!(
            !lines.contains(&leaked.to_string().as_str()),
            "fd {leaked} leaked: {text}"
        );
        assert_eq!(limit, CellLimits::OPEN_FILES.to_string());
    }
}
