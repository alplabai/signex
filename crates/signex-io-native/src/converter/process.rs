//! A converter process and its pipes: started in its own process group so
//! a stop kills everything it started, with stdout read line by line into a
//! bounded queue and stderr's tail kept, neither ever waited on forever.
//!
//! On Windows a Job object stands in for the process group (`job.rs`);
//! when the system refuses one, only the converter itself is killed
//! (`docs/LIBRARY_CONVERTER_CONTRACT.md` §6).

use std::io::Read;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use signex_library::ports::{ConverterLine, ConverterRun};

#[cfg(windows)]
use super::job::Job;
use super::lines::LineSplitter;

/// The name these lines are logged under: the one Messages has always shown.
const LOG: &str = "signex_app::library_import::process";

/// Lines queued between the reader thread and the run loop.
const LINE_QUEUE: usize = 256;

/// Bound on the stderr tail kept for the error message.
const STDERR_TAIL: usize = 4 << 10;

/// How long the pipes may stay open after the converter exited.
const PIPE_GRACE: Duration = Duration::from_secs(2);

#[cfg(unix)]
fn kill_group_id(group: u32) {
    let Ok(group) = libc::pid_t::try_from(group) else {
        return;
    };
    // SAFETY: killpg only sends a signal, to the group the converter was
    // started in (`process_group(0)`).
    if unsafe { libc::killpg(group, libc::SIGKILL) } != 0 {
        let error = std::io::Error::last_os_error();
        tracing::debug!(target: LOG, "library import: killpg: {error}");
    }
}

/// A started converter.
pub(super) struct Running {
    pub(super) child: Child,
    lines: mpsc::Receiver<ConverterLine>,
    stdout_open: bool,
    stderr: Arc<Mutex<Vec<u8>>>,
    stderr_done: Arc<AtomicBool>,
    /// The exit [`Self::try_wait`] saw, left unreaped so the converter's pid
    /// keeps holding its group id for the group kills after it; reaped on
    /// drop.
    #[cfg(unix)]
    exit_seen: Option<ExitStatus>,
    /// The job the converter and what it starts run in; dropping the last
    /// handle kills them. `None` when the system refused one.
    #[cfg(windows)]
    job: Option<Job>,
}

/// What one poll of stdout gave.
pub(super) enum Polled {
    Line(ConverterLine),
    Nothing,
    /// Stdout reached its end (or its total cap).
    Closed,
}

impl Running {
    /// Start the program of `run` in its folder.
    pub(super) fn spawn(run: &ConverterRun) -> std::io::Result<Self> {
        #[allow(
            clippy::disallowed_methods,
            reason = "runs an external library converter, not a browser or viewer"
        )]
        let mut builder = Command::new(&run.program);
        builder
            .args(&run.args)
            .current_dir(&run.folder)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            builder.process_group(0);
        }
        // Started suspended, so nothing runs before it is in its job.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            builder.creation_flags(super::job::CREATE_SUSPENDED);
        }
        let mut child = builder.spawn()?;
        #[cfg(windows)]
        let job = Job::holding(&child);
        #[cfg(windows)]
        if let Err(e) = super::job::resume(&child) {
            // A converter that cannot be resumed would hang the run.
            if let Err(why) = child.kill() {
                tracing::warn!(target: LOG, "library import: the suspended converter was not killed: {why}");
            }
            if let Err(why) = child.wait() {
                tracing::warn!(target: LOG, "library import: the suspended converter was not reaped: {why}");
            }
            return Err(e);
        }
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let stderr_done = Arc::new(AtomicBool::new(false));
        drain_tail(child.stderr.take(), stderr.clone(), stderr_done.clone());
        let lines = read_lines(child.stdout.take(), run.stdout_cap);
        Ok(Self {
            child,
            lines,
            stdout_open: true,
            stderr,
            stderr_done,
            #[cfg(unix)]
            exit_seen: None,
            #[cfg(windows)]
            job,
        })
    }

    pub(super) fn stdout_open(&self) -> bool {
        self.stdout_open
    }

    /// Wait up to `timeout` for the next stdout line.
    pub(super) fn poll_line(&mut self, timeout: Duration) -> Polled {
        if !self.stdout_open {
            std::thread::sleep(timeout);
            return Polled::Closed;
        }
        match self.lines.recv_timeout(timeout) {
            Ok(line) => Polled::Line(line),
            Err(mpsc::RecvTimeoutError::Timeout) => Polled::Nothing,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                self.stdout_open = false;
                Polled::Closed
            }
        }
    }

    /// The exit status once the converter has ended. On Unix it is seen
    /// without reaping it: until the run drops it, its pid holds the group
    /// id, so a later [`Self::kill_group`] can never signal a group the
    /// system has handed out again. Elsewhere seeing the exit reaps it.
    pub(super) fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        #[cfg(unix)]
        {
            if self.exit_seen.is_none() {
                self.exit_seen = peek_exit(self.child.id())?;
            }
            Ok(self.exit_seen)
        }
        #[cfg(not(unix))]
        {
            self.child.try_wait()
        }
    }

    /// After the converter exited: hand over the lines still in its pipe for
    /// at most [`PIPE_GRACE`].
    pub(super) fn drain_after_exit(&mut self, on_line: &mut dyn FnMut(ConverterLine)) {
        let deadline = Instant::now() + PIPE_GRACE;
        while self.stdout_open {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            if let Polled::Line(line) = self.poll_line(left.min(Duration::from_millis(50))) {
                on_line(line);
            }
        }
        while !self.stderr_done.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        if self.stdout_open || !self.stderr_done.load(Ordering::Acquire) {
            tracing::warn!(target: LOG, "library import: the converter left a process holding its output; stopped");
        }
    }

    /// Kill what the exited converter left running.
    pub(super) fn kill_left_behind(&self) {
        self.kill_group();
        #[cfg(windows)]
        self.wait_job_empty();
    }

    /// The last bytes of stderr read so far.
    pub(super) fn stderr_tail(&self) -> String {
        let kept = self.stderr.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&kept).into_owned()
    }

    /// Kill the converter and everything it started, and reap it.
    pub(super) fn stop(&mut self) {
        self.kill_group();
        if let Err(e) = self.child.kill() {
            tracing::debug!(target: LOG, "library import: kill: {e}");
        }
        if let Err(e) = self.child.wait() {
            tracing::debug!(target: LOG, "library import: reap: {e}");
        }
        #[cfg(windows)]
        self.wait_job_empty();
    }

    /// What the converter started holds files open until it has ended, and
    /// the run removes or restores the output next: wait for the job to
    /// empty, for at most [`PIPE_GRACE`].
    #[cfg(windows)]
    fn wait_job_empty(&self) {
        self.job.iter().for_each(|job| job.wait_empty(PIPE_GRACE));
    }

    /// Kill whatever is left in the converter's process group (its Job
    /// object on Windows). On Unix the converter is reaped only when the run
    /// drops it, so its pid still holds the group id and this only reaches
    /// what it started.
    fn kill_group(&self) {
        #[cfg(unix)]
        kill_group_id(self.child.id());
        #[cfg(windows)]
        self.job.iter().for_each(|job| job.terminate());
    }
}

#[cfg(unix)]
impl Drop for Running {
    /// Reap an exit [`Running::try_wait`] saw: no group kill follows now.
    fn drop(&mut self) {
        if self.exit_seen.is_some()
            && let Err(e) = self.child.wait()
        {
            tracing::debug!(target: LOG, "library import: reap: {e}");
        }
    }
}

/// The exit of child `pid` if it has ended, left unreaped (`WNOWAIT`).
#[cfg(unix)]
fn peek_exit(pid: u32) -> std::io::Result<Option<ExitStatus>> {
    use std::os::unix::process::ExitStatusExt as _;
    // SAFETY: a zeroed siginfo_t is a valid buffer for waitid to fill.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let options = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    // SAFETY: waitid only writes `info`; WNOWAIT leaves the child unreaped.
    if unsafe { libc::waitid(libc::P_PID, pid, &mut info, options) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: waitid filled the SIGCHLD fields, or left `info` zeroed when
    // the child has not exited.
    let (exited, code) = unsafe { (info.si_pid(), info.si_status()) };
    if exited == 0 {
        return Ok(None);
    }
    Ok(Some(ExitStatus::from_raw(wait_status(info.si_code, code))))
}

/// The `waitpid` status word for a `waitid` `si_code` and `si_status`.
#[cfg(unix)]
fn wait_status(si_code: libc::c_int, si_status: libc::c_int) -> libc::c_int {
    match si_code {
        libc::CLD_KILLED => si_status & 0x7f,
        libc::CLD_DUMPED => (si_status & 0x7f) | 0x80,
        _ => (si_status & 0xff) << 8,
    }
}

/// Read stdout on a thread into a bounded queue that closes at the end of
/// the stream, or once `cap` bytes were read.
fn read_lines<R: Read + Send + 'static>(
    pipe: Option<R>,
    cap: usize,
) -> mpsc::Receiver<ConverterLine> {
    let (tx, rx) = mpsc::sync_channel(LINE_QUEUE);
    // A blocking pipe read of a child process: the child would stall on a
    // full pipe if nobody drained it.
    std::thread::spawn(move || {
        let Some(mut pipe) = pipe else {
            return;
        };
        let mut splitter = LineSplitter::default();
        let mut chunk = [0u8; 8192];
        let mut lines = Vec::new();
        let mut total = 0usize;
        loop {
            let n = match pipe.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            total += n;
            if total > cap {
                tracing::warn!(target: LOG, "library import: converter output passed {cap} bytes; stopped reading");
                return;
            }
            splitter.push(&chunk[..n], &mut lines);
            for line in lines.drain(..) {
                if tx.send(line).is_err() {
                    return;
                }
            }
        }
        if let Some(last) = splitter.finish()
            && tx.send(last).is_err()
        {
            tracing::debug!(target: LOG, "library import: the run stopped listening");
        }
    });
    rx
}

/// Read stderr to its end on a thread, keeping the last bytes in `kept`.
fn drain_tail<R: Read + Send + 'static>(
    pipe: Option<R>,
    kept: Arc<Mutex<Vec<u8>>>,
    done: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        if let Some(mut pipe) = pipe {
            let mut chunk = [0u8; 8192];
            loop {
                let n = match pipe.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                kept.extend_from_slice(&chunk[..n]);
                let excess = kept.len().saturating_sub(STDERR_TAIL);
                kept.drain(..excess);
            }
        }
        done.store(true, Ordering::Release);
    });
}
