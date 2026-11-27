//! The runner the app uses when the runtime is installed: each cell in a
//! fresh worker process (DECISIONS 2026-11-27, Q60), confined before it
//! reads its cell ([`crate::confine`]), with a clean environment and the
//! project as its working folder. The worker is killed when the cell runs
//! past its time limit or the run's, or when Esc sets the [`StopFlag`]; a
//! killed or crashed worker takes nothing of the app with it.

use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use signex_notebook::cell::{
    CellError, CellRun, CellRunner, Figure, PolicyRoots, RunOutput, RuntimeStatus,
};

use crate::confine;
use crate::folders::{linked_cell_folder, make_real_folder};
use crate::install::InstalledRuntime;
use crate::limits::CellLimits;
use crate::protocol::{WORKER_PROTOCOL, WorkerReply, WorkerRequest};

/// How often a running worker is looked at.
const POLL: Duration = Duration::from_millis(10);
/// The stderr tail kept for a worker that failed.
const STDERR_TAIL: usize = 8 << 10;
/// The folders inside the project the host makes before a run, so the
/// worker can write its scratch files there.
const SCRATCH: [&str; 2] = [".signex/cells/tmp", ".signex/cells/matplotlib"];

/// Esc: stop the running cell and run no more of this run.
#[derive(Debug, Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Runs each cell in a worker of `runtime`. One runner is one run: Run
/// cell, Run all or an export, and its run time limit counts from
/// [`ProcessRunner::new`].
#[derive(Debug)]
pub struct ProcessRunner {
    runtime: InstalledRuntime,
    limits: CellLimits,
    stop: StopFlag,
    run_deadline: Instant,
}

impl ProcessRunner {
    pub fn new(runtime: InstalledRuntime, limits: CellLimits, stop: StopFlag) -> Self {
        let run_deadline = Instant::now() + limits.run_time();
        Self {
            runtime,
            limits,
            stop,
            run_deadline,
        }
    }
}

impl CellRunner for ProcessRunner {
    fn status(&self) -> RuntimeStatus {
        self.runtime.status()
    }

    fn run(&self, run: CellRun<'_>) -> RunOutput {
        let started = Instant::now();
        let mut output = self.run_worker(&run);
        output.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        output
    }
}

/// How a worker ended.
enum Ended {
    Exited(std::process::ExitStatus),
    Stopped,
    TimedOut(u32),
}

impl ProcessRunner {
    fn run_worker(&self, run: &CellRun<'_>) -> RunOutput {
        if self.stop.is_stopped() {
            return failed(CellError::Stopped);
        }
        if !confine::cells_run_here() {
            return worker_failed(crate::RuntimeProblem::NoConfinement.to_string());
        }
        let left = self.run_deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return failed(CellError::TimedOut {
                seconds: self.limits.run_seconds,
            });
        }
        let (limit, seconds) = if left < self.limits.cell_time() {
            (left, self.limits.run_seconds)
        } else {
            (self.limits.cell_time(), self.limits.cell_seconds)
        };
        let roots = self.roots(run.policy.roots());
        let project = PathBuf::from(&roots.project);
        if let Some(linked) = linked_cell_folder(&project) {
            return worker_failed(format!(
                "{} is a link or not a folder; cells do not run through it",
                linked.display()
            ));
        }
        if let Err(error) = make_scratch(&project) {
            return worker_failed(format!("the cells' folder could not be made: {error}"));
        }
        let request = WorkerRequest {
            protocol: WORKER_PROTOCOL,
            label: run.cell.label.clone(),
            source: run.cell.source.clone(),
            inputs: run.inputs.to_vec(),
            roots,
            limits: self.limits,
        };
        match self.spawn_and_wait(&project, &request, limit, seconds) {
            Ok(output) => output,
            Err(why) => worker_failed(why),
        }
    }

    /// The policy's folders as the worker gets them: the project with its
    /// links resolved, and the runtime's folder added to the read-only ones.
    fn roots(&self, given: &PolicyRoots) -> PolicyRoots {
        let resolve = |path: &str| {
            std::fs::canonicalize(path)
                .map_or_else(|_| path.to_string(), |p| p.to_string_lossy().into_owned())
        };
        let runtime = resolve(&self.runtime.root.to_string_lossy());
        let mut read_only: Vec<String> = given.read_only.iter().map(|p| resolve(p)).collect();
        if !read_only.contains(&runtime) {
            read_only.push(runtime);
        }
        PolicyRoots {
            project: resolve(&given.project),
            read_only,
        }
    }

    fn spawn_and_wait(
        &self,
        project: &Path,
        request: &WorkerRequest,
        limit: Duration,
        seconds: u32,
    ) -> Result<RunOutput, String> {
        let mut command = self.command(project, seconds);
        let mut child = command
            .spawn()
            .map_err(|error| format!("the Python worker did not start: {error}"))?;
        // Confined before it reads its cell: until the request arrives the
        // worker runs no cell code.
        let guard = match confine::attach(&child, &self.limits) {
            Ok(guard) => guard,
            Err(error) => {
                reap(&mut child, None);
                return Err(format!("the Python worker could not be confined: {error}"));
            }
        };
        let reply = read_capped(child.stdout.take(), self.limits.reply_bytes());
        let stderr = tail(child.stderr.take());
        let sent = child.stdin.take().map(|mut stdin| {
            serde_json::to_writer(&mut stdin, request)
                .map_err(std::io::Error::from)
                .and_then(|()| stdin.flush())
        });
        if let Some(Err(error)) = sent {
            reap(&mut child, Some(&guard));
            return Err(format!(
                "the cell could not be handed to the worker: {error}"
            ));
        }
        let started = Instant::now();
        let ended = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ended::Exited(status),
                Ok(None) => {}
                Err(error) => {
                    reap(&mut child, Some(&guard));
                    return Err(format!("the Python worker could not be watched: {error}"));
                }
            }
            if self.stop.is_stopped() {
                reap(&mut child, Some(&guard));
                break Ended::Stopped;
            }
            if started.elapsed() >= limit {
                reap(&mut child, Some(&guard));
                break Ended::TimedOut(seconds);
            }
            std::thread::sleep(POLL);
        };
        // A worker that exited and was reaped is not signalled again (its
        // group id may be another's by now); on Windows the job, dropped
        // at the end of this call, takes anything left with it.
        let status = match ended {
            Ended::Stopped => return Ok(failed(CellError::Stopped)),
            Ended::TimedOut(seconds) => return Ok(failed(CellError::TimedOut { seconds })),
            Ended::Exited(status) => status,
        };
        let bytes = reply.join().unwrap_or_default();
        match serde_json::from_slice::<WorkerReply>(&bytes) {
            Ok(reply) if reply.protocol == WORKER_PROTOCOL => {
                let mut output = reply.output;
                enforce_caps(&mut output, &self.limits);
                Ok(output)
            }
            Ok(reply) => Err(format!(
                "the Python worker speaks protocol {}, this Signex {WORKER_PROTOCOL}",
                reply.protocol
            )),
            Err(_) => Ok(ended_without_reply(status, &stderr, &self.limits)),
        }
    }

    /// The worker's command: a clean environment (no `PYTHONPATH`,
    /// `PYTHONHOME` or user site from the person's), the project as its
    /// working folder, and the OS limits.
    fn command(&self, project: &Path, seconds: u32) -> Command {
        #[allow(
            clippy::disallowed_methods,
            reason = "starts the notebook cell worker of the installed Python runtime, not a viewer"
        )]
        let mut command = Command::new(self.runtime.worker());
        let scratch = |folder: &str| project.join(folder).to_string_lossy().into_owned();
        command
            .env_clear()
            .env("PYTHONNOUSERSITE", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("PYTHONIOENCODING", "utf-8")
            .env("MPLBACKEND", "svg")
            .env("MPLCONFIGDIR", scratch(SCRATCH[1]))
            .env("TMPDIR", scratch(SCRATCH[0]))
            .env("TEMP", scratch(SCRATCH[0]))
            .env("TMP", scratch(SCRATCH[0]))
            .env("OPENBLAS_NUM_THREADS", "1")
            .env("OMP_NUM_THREADS", "1")
            .env("MKL_NUM_THREADS", "1")
            .current_dir(project)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Windows needs its own folder to load the system libraries.
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        confine::prepare(&mut command, &self.limits, seconds);
        command
    }
}

/// The scratch folders, made one real folder at a time: never through a
/// link a received project planted.
fn make_scratch(project: &Path) -> std::io::Result<()> {
    for folder in SCRATCH {
        make_real_folder(project, folder)?;
    }
    Ok(())
}

/// Kill and reap `child`, and its job or group when it has one.
fn reap(child: &mut Child, guard: Option<&confine::Guard>) {
    if let Some(guard) = guard {
        guard.kill();
    }
    // Already gone is fine: it was killed or exited meanwhile.
    let _gone = child.kill();
    let _reaped = child.wait();
}

fn failed(error: CellError) -> RunOutput {
    RunOutput {
        error: Some(error),
        ..RunOutput::default()
    }
}

fn worker_failed(message: String) -> RunOutput {
    failed(CellError::Raised {
        line: None,
        kind: "WorkerError".into(),
        message,
    })
}

/// A worker that ended with no answer: past its CPU or memory limit, or
/// crashed.
fn ended_without_reply(
    status: std::process::ExitStatus,
    stderr: &Arc<Mutex<Vec<u8>>>,
    limits: &CellLimits,
) -> RunOutput {
    if let Some(error) = confine::limit_error(status, limits) {
        return failed(error);
    }
    let kept = stderr.lock().unwrap_or_else(PoisonError::into_inner);
    let last = String::from_utf8_lossy(&kept)
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .to_string();
    worker_failed(format!("the Python worker stopped ({status}) {last}"))
}

/// Hold the answer to the limits whatever the worker said: the printed
/// text cut at [`CellLimits::text_bytes`], at most
/// [`CellLimits::figures`] figures, none past [`CellLimits::figure_bytes`].
pub(crate) fn enforce_caps(output: &mut RunOutput, limits: &CellLimits) {
    let cap = usize::try_from(limits.text_bytes).unwrap_or(usize::MAX);
    let mut over = None;
    if output.stdout.len() > cap {
        let mut cut = cap;
        while !output.stdout.is_char_boundary(cut) {
            cut -= 1;
        }
        output.stdout.truncate(cut);
        over = Some(format!(
            "the cell printed more than {} bytes; the rest was cut",
            limits.text_bytes
        ));
    }
    let figure_cap = usize::try_from(limits.figure_bytes).unwrap_or(usize::MAX);
    let before = output.figures.len();
    output
        .figures
        .retain(|figure: &Figure| figure.svg.len() <= figure_cap);
    if output.figures.len() < before {
        over = Some(format!(
            "a figure was larger than {} bytes and was left out",
            limits.figure_bytes
        ));
    }
    let count = usize::try_from(limits.figures).unwrap_or(usize::MAX);
    if output.figures.len() > count {
        output.figures.truncate(count);
        over = Some(format!(
            "the cell drew more than {} figures; the rest were left out",
            limits.figures
        ));
    }
    if let (Some(message), None) = (over, &output.error) {
        output.error = Some(CellError::Raised {
            line: None,
            kind: "OutputLimitError".into(),
            message,
        });
    }
}

/// Read `pipe` to its end on a thread, keeping at most `cap` bytes; past
/// that the answer is not one (the worker is held to the limits).
fn read_capped<R: Read + Send + 'static>(
    pipe: Option<R>,
    cap: u64,
) -> std::thread::JoinHandle<Vec<u8>> {
    // A blocking pipe read of the worker, on the run's own thread pool
    // thread: the worker would stall on a full pipe if nobody drained it.
    // ast-grep-ignore: no-raw-spawn
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        if let Some(pipe) = pipe {
            let mut limited = pipe.take(cap.saturating_add(1));
            if limited.read_to_end(&mut kept).is_err() || kept.len() as u64 > cap {
                kept.clear();
            }
            // Drain the rest so the worker never blocks on a full pipe.
            let mut rest = limited.into_inner();
            let mut sink = [0u8; 8192];
            while matches!(rest.read(&mut sink), Ok(n) if n > 0) {}
        }
        kept
    })
}

/// Read `pipe` to its end on a thread, keeping its last bytes.
fn tail<R: Read + Send + 'static>(pipe: Option<R>) -> Arc<Mutex<Vec<u8>>> {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let shared = kept.clone();
    // ast-grep-ignore: no-raw-spawn
    std::thread::spawn(move || {
        let Some(mut pipe) = pipe else {
            return;
        };
        let mut chunk = [0u8; 4096];
        while let Ok(n) = pipe.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let mut kept = shared.lock().unwrap_or_else(PoisonError::into_inner);
            kept.extend_from_slice(&chunk[..n]);
            let excess = kept.len().saturating_sub(STDERR_TAIL);
            kept.drain(..excess);
        }
    });
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> CellLimits {
        CellLimits {
            text_bytes: 8,
            figures: 2,
            figure_bytes: 10,
            ..CellLimits::DEFAULT
        }
    }

    fn figure(svg: &str) -> Figure {
        Figure {
            svg: svg.into(),
            caption: String::new(),
        }
    }

    #[test]
    fn printed_text_past_its_cap_is_cut_and_named() {
        let mut output = RunOutput {
            stdout: "ΔΔΔΔΔ".into(),
            ..RunOutput::default()
        };
        enforce_caps(&mut output, &limits());
        assert_eq!(output.stdout, "ΔΔΔΔ", "cut on a character");
        assert!(matches!(
            output.error,
            Some(CellError::Raised { ref kind, .. }) if kind == "OutputLimitError"
        ));
    }

    #[test]
    fn figures_past_their_count_or_size_are_left_out() {
        let mut output = RunOutput {
            figures: vec![figure("<a/>"), figure("<b/>"), figure("<c/>")],
            ..RunOutput::default()
        };
        enforce_caps(&mut output, &limits());
        assert_eq!(output.figures.len(), 2);
        assert!(output.error.is_some());
        let mut output = RunOutput {
            figures: vec![figure("<svg>much too long</svg>"), figure("<a/>")],
            ..RunOutput::default()
        };
        enforce_caps(&mut output, &limits());
        assert_eq!(output.figures, vec![figure("<a/>")]);
        assert!(output.error.is_some());
    }

    #[test]
    fn an_answer_within_the_caps_is_kept_as_it_is() {
        let mut output = RunOutput {
            stdout: "1.02 A\n".into(),
            figures: vec![figure("<a/>")],
            ..RunOutput::default()
        };
        let kept = output.clone();
        enforce_caps(&mut output, &limits());
        assert_eq!(output, kept);
    }

    #[test]
    fn a_stopped_run_starts_no_worker() {
        let stop = StopFlag::new();
        stop.stop();
        let runtime = InstalledRuntime {
            root: PathBuf::from("/nonexistent/runtime"),
            manifest: crate::install::RuntimeManifest {
                format: String::new(),
                python: "3.12.7".into(),
                platform: String::new(),
                worker: "bin/none".into(),
                protocol: WORKER_PROTOCOL,
                files: Default::default(),
            },
        };
        let runner = ProcessRunner::new(runtime, CellLimits::DEFAULT, stop);
        let (cells, _) = signex_notebook::cell::cells_in(
            "design.snxnbk",
            "#python(label: \"a\")[```python\nprint(1)\n```]\n",
        );
        let policy = signex_notebook::cell::SandboxPolicy::new("/work/p");
        let output = runner.run(CellRun {
            cell: &cells[0],
            inputs: &[],
            policy: &policy,
        });
        assert_eq!(output.error, Some(CellError::Stopped));
        assert_eq!(
            runner.status(),
            RuntimeStatus::Ready {
                version: "Python 3.12.7".into()
            }
        );
    }

    fn missing_runtime() -> InstalledRuntime {
        InstalledRuntime {
            root: PathBuf::from("/nonexistent/runtime"),
            manifest: crate::install::RuntimeManifest {
                format: String::new(),
                python: "3.12.7".into(),
                platform: String::new(),
                worker: "bin/none".into(),
                protocol: WORKER_PROTOCOL,
                files: Default::default(),
            },
        }
    }

    fn run_in(project: &Path) -> RunOutput {
        let runner = ProcessRunner::new(missing_runtime(), CellLimits::DEFAULT, StopFlag::new());
        let (cells, _) = signex_notebook::cell::cells_in(
            "design.snxnbk",
            "#python(label: \"a\")[```python\nprint(1)\n```]\n",
        );
        let policy = signex_notebook::cell::SandboxPolicy::new(&project.to_string_lossy());
        runner.run(CellRun {
            cell: &cells[0],
            inputs: &[],
            policy: &policy,
        })
    }

    fn worker_message(output: &RunOutput) -> String {
        match &output.error {
            Some(CellError::Raised { kind, message, .. }) if kind == "WorkerError" => {
                message.clone()
            }
            other => panic!("not a worker error: {other:?}"),
        }
    }

    /// M3: a received project whose `.signex/cells` is a link out runs no
    /// worker, and no scratch folder is made at the link's target.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_linked_cell_folder_runs_no_worker() {
        let project = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join(".signex")).unwrap();
        std::os::unix::fs::symlink(outside.path(), project.path().join(".signex/cells")).unwrap();
        let output = run_in(project.path());
        assert!(worker_message(&output).contains("is a link"), "{output:?}");
        assert!(!outside.path().join("tmp").exists());
        assert!(!outside.path().join("matplotlib").exists());
    }

    /// M2 (Caner, 2026-11-27, #3215): where the OS cannot confine a worker
    /// no cell runs, and the reason says so.
    #[test]
    fn cells_run_only_where_the_os_confines_the_worker() {
        assert_eq!(
            confine::cells_run_here(),
            cfg!(target_os = "linux"),
            "the one switch"
        );
        if confine::cells_run_here() {
            return;
        }
        let project = tempfile::tempdir().unwrap();
        let output = run_in(project.path());
        assert_eq!(
            worker_message(&output),
            crate::RuntimeProblem::NoConfinement.to_string()
        );
        assert!(!project.path().join(".signex").exists(), "nothing made");
    }
}
