//! The runner the app uses when the runtime is installed: each cell in a
//! fresh worker process (DECISIONS 2026-11-27, Q60), confined before it
//! reads its cell ([`crate::confine`]), with a clean environment and the
//! project as its working folder. The worker is killed when the cell runs
//! past its time limit or the run's, or when Esc sets the [`StopFlag`]; a
//! killed or crashed worker takes nothing of the app with it.

use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use signex_notebook::cell::{
    CELL_OUTPUT_DIR, CellError, CellRun, CellRunner, Figure, OutputLimitKind, PolicyRoots,
    RunOutput, RuntimeStatus, WorkerProblem,
};

use crate::confine;
use crate::folders::{hard_linked_file, linked_cell_folder, make_real_folder};
use crate::install::InstalledRuntime;
use crate::limits::CellLimits;
use crate::protocol::{WORKER_PROTOCOL, WorkerReply, WorkerRequest};
use crate::sweep;

/// How often a running worker is looked at.
const POLL: Duration = Duration::from_millis(10);
/// Every this many looks (50 × 10 ms: about every half second), the cell
/// folders are counted against their quota; a cell is stopped once past
/// it, and what it wrote before the count saw it stays.
const QUOTA_EVERY: u32 = 50;
/// The stderr tail kept for a worker that failed.
const STDERR_TAIL: usize = 8 << 10;
/// The folder inside the project the host makes before a run, so the
/// worker can write its scratch files there.
const SCRATCH: &str = ".signex/cells/tmp";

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
    /// [`confine::cells_run_here`], held so a test can stand in another
    /// platform's answer.
    confined_here: bool,
    /// Files the app has open or is saving, links resolved: the sweep
    /// never moves them.
    protected: Vec<PathBuf>,
    /// The cell folders' bytes when the run's first cell started: the
    /// quota is the run's, not each cell's (review 3, M2).
    baseline: std::sync::OnceLock<u64>,
    /// The hash of the helper files the run was allowed with; a cell whose
    /// helpers hash otherwise at its start does not run (review of the
    /// 2026-11-28 rulings, minor 3). `None`: not given (a test of one cell).
    approved_helpers: Option<String>,
}

impl ProcessRunner {
    pub fn new(runtime: InstalledRuntime, limits: CellLimits, stop: StopFlag) -> Self {
        let run_deadline = Instant::now() + limits.run_time();
        Self {
            runtime,
            limits,
            stop,
            run_deadline,
            confined_here: confine::cells_run_here(),
            protected: Vec::new(),
            baseline: std::sync::OnceLock::new(),
            approved_helpers: None,
        }
    }

    /// The files the sweep never moves or names: the ones given, and the
    /// main notebook and what it includes as they are on disk now.
    fn protected_now(&self, project: &Path) -> Vec<PathBuf> {
        let mut files = self.protected.clone();
        for file in sweep::notebook_files(project) {
            files.push(std::fs::canonicalize(&file).unwrap_or(file));
        }
        files
    }

    /// The runner, never moving `files` (the notebook and the chapters the
    /// app has open) when it sweeps the cell folders after a run.
    pub fn protecting(mut self, files: impl IntoIterator<Item = PathBuf>) -> Self {
        for file in files {
            let real = std::fs::canonicalize(&file).unwrap_or(file);
            self.protected.push(real);
        }
        self
    }

    /// The runner, starting workers although [`confine::cells_run_here`]
    /// is still off: for the escape tests to prove the Windows
    /// AppContainer before the switch turns on (#3215). Never in the app.
    #[cfg(all(windows, feature = "escape-tests"))]
    #[doc(hidden)]
    pub fn confining_for_escape_tests(mut self) -> Self {
        self.confined_here = true;
        self
    }

    /// The runner of a run allowed for the helper files whose
    /// `helpers_hash` is `helpers`: each cell checks them again before it
    /// starts, so a helper an earlier cell or a pull changed is caught.
    pub fn approving_helpers(mut self, helpers: impl Into<String>) -> Self {
        self.approved_helpers = Some(helpers.into());
        self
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
    /// Its status and the CPU it spent (zero where the OS does not say).
    Exited(std::process::ExitStatus, Duration),
    Stopped,
    TimedOut(u32),
}

impl ProcessRunner {
    fn run_worker(&self, run: &CellRun<'_>) -> RunOutput {
        if self.stop.is_stopped() {
            return failed(CellError::Stopped);
        }
        if !self.confined_here {
            return worker_failed(WorkerProblem::NoConfinement);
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
            return worker_failed(WorkerProblem::LinkedFolder {
                path: linked.display().to_string(),
            });
        }
        // The folders a cell writes in, each one real folder at a time: the
        // worker's Landlock opens only folders that are there (Caner,
        // 2026-11-28: notebook/cell-output/, not all of notebook/).
        let made = make_real_folder(&project, SCRATCH)
            .and_then(|_| make_real_folder(&project, CELL_OUTPUT_DIR));
        if let Err(error) = made {
            return worker_failed(WorkerProblem::ScratchFolder {
                why: error.to_string(),
            });
        }
        // A file in a write folder with another name (a hard link a
        // received project brought) would let a cell write that other
        // name, the notebook perhaps: no run (review of the 2026-11-28
        // rulings, M1).
        // And no helper file under notebook/ that could not be checked
        // (bytecode, a link out, too many, unreadable): the app asked about
        // the helpers it could hash, so no cell runs past what it could not
        // (review of the 2026-11-28 rulings, M2 and M3).
        let checked = hard_linked_file(&project)
            .and_then(|()| crate::helpers::notebook_helpers(&project))
            .and_then(|files| {
                let now = signex_notebook::cell::helpers_hash(&files);
                match &self.approved_helpers {
                    Some(approved) if *approved != now => Err(WorkerProblem::HelpersChanged),
                    _ => Ok(()),
                }
            });
        if let Err(problem) = checked {
            return worker_failed(problem);
        }
        // Matplotlib's settings and caches: the app's own folder outside the
        // project, never one a received project brought.
        let config = match AppFolders::make(&self.runtime.root) {
            Ok(config) => config,
            Err(error) => {
                return worker_failed(WorkerProblem::ScratchFolder {
                    why: error.to_string(),
                });
            }
        };
        let request = WorkerRequest {
            protocol: WORKER_PROTOCOL,
            label: run.cell.label.clone(),
            source: run.cell.source.clone(),
            inputs: run.inputs.to_vec(),
            roots,
            limits: self.limits,
            cpu_seconds: seconds,
        };
        let before = sweep::look(&project);
        let baseline = *self.baseline.get_or_init(|| before.bytes);
        let ran = self.spawn_and_wait(&project, &config, &request, limit, seconds, baseline);
        // Whatever the worker said, what it left in the cell folders decides
        // last (native code passes the hook, not this).
        let protected = self.protected_now(&project);
        let swept = sweep::sweep(&project, &before, baseline, &unique_name(), &protected);
        match (swept, ran) {
            (Some(problem), _) | (None, Err(problem)) => worker_failed(problem),
            (None, Ok(output)) => output,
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
        folders: &AppFolders,
        request: &WorkerRequest,
        limit: Duration,
        seconds: u32,
        baseline: u64,
    ) -> Result<RunOutput, WorkerProblem> {
        let mut command = self.command(project, folders, seconds);
        // Confined before it reads its cell: until the request arrives the
        // worker runs no cell code (on Windows, none at all).
        let (mut child, guard) = confine::start(
            &mut command,
            &self.limits,
            project,
            &request.roots.read_only,
            &folders.start,
        )?;
        let reply = read_capped(child.stdout.take(), self.limits.reply_bytes());
        let stderr = tail(child.stderr.take());
        let sent = child.stdin.take().map(|mut stdin| {
            serde_json::to_writer(&mut stdin, request)
                .map_err(std::io::Error::from)
                .and_then(|()| stdin.flush())
        });
        if let Some(Err(error)) = sent {
            reap(&mut child, Some(&guard));
            return Err(WorkerProblem::HandOff {
                why: error.to_string(),
            });
        }
        let started = Instant::now();
        let mut looks = 0u32;
        let ended = loop {
            match child.try_wait() {
                Ok(Some((status, cpu))) => break Ended::Exited(status, cpu),
                Ok(None) => {}
                Err(error) => {
                    reap(&mut child, Some(&guard));
                    return Err(WorkerProblem::NotWatched {
                        why: error.to_string(),
                    });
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
            looks = looks.wrapping_add(1);
            if looks.is_multiple_of(QUOTA_EVERY)
                && let Some(problem) = sweep::over_quota(baseline, &sweep::look(project))
            {
                reap(&mut child, Some(&guard));
                return Err(problem);
            }
            std::thread::sleep(POLL);
        };
        // A worker that exited and was reaped is not signalled again (its
        // group id may be another's by now); on Windows the job, dropped
        // at the end of this call, takes anything left with it.
        let (status, cpu) = match ended {
            Ended::Stopped => return Ok(failed(CellError::Stopped)),
            Ended::TimedOut(seconds) => return Ok(failed(CellError::TimedOut { seconds })),
            Ended::Exited(status, cpu) => (status, cpu),
        };
        let bytes = reply.join().unwrap_or_default();
        match serde_json::from_slice::<WorkerReply>(&bytes) {
            Ok(reply) => accept_reply(reply, &self.limits),
            Err(_) => {
                let ending = Ending {
                    status,
                    seconds,
                    ran: started.elapsed(),
                    cpu,
                };
                Ok(ended_without_reply(&ending, &stderr, &self.limits))
            }
        }
    }

    /// The worker's command: a clean environment (no `PYTHONPATH`,
    /// `PYTHONHOME` or user site from the person's), the project as its
    /// the app's empty start folder as its working folder (never the
    /// project), Matplotlib's folder, and the OS limits.
    fn command(&self, project: &Path, folders: &AppFolders, seconds: u32) -> Command {
        #[allow(
            clippy::disallowed_methods,
            reason = "starts the notebook cell worker of the installed Python runtime, not a viewer"
        )]
        let mut command = Command::new(self.runtime.worker());
        let scratch = project.join(SCRATCH).to_string_lossy().into_owned();
        command
            .env_clear()
            .env("PYTHONNOUSERSITE", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("PYTHONIOENCODING", "utf-8")
            .env("MPLBACKEND", "svg")
            .env("MPLCONFIGDIR", &folders.settings)
            .env("TMPDIR", &scratch)
            .env("TEMP", &scratch)
            .env("TMP", &scratch)
            .env("OPENBLAS_NUM_THREADS", "1")
            .env("OMP_NUM_THREADS", "1")
            .env("MKL_NUM_THREADS", "1")
            // One malloc arena for every thread: glibc reserves up to 64 MiB
            // of address space per thread arena, so 14 threads filled the
            // 1 GiB cap before the cell's 64-thread cap was reached.
            .env("MALLOC_ARENA_MAX", "1")
            // Not the project: the libraries load from an empty folder of
            // the app's, so no file a received project ships (a
            // `matplotlibrc` Matplotlib would evaluate) is read before the
            // sandbox closes; the bridge moves into the project last
            // (review 3, blocker 1).
            .current_dir(&folders.start)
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

/// Matplotlib's settings and caches (`MPLCONFIGDIR`), relative to the
/// person's data folder that holds the runtime: the app's, never the
/// project's, so settings a received project ships are never read
/// (security review 2, minor 8). It is kept between runs so the font cache
/// is built once, not on every cell (a fresh folder rebuilt it each time:
/// slow, and its build starts a thread). Workers write it only while they
/// load the libraries; a cell cannot, as Landlock and the hook hold its
/// writes to the project's cell folders.
const SETTINGS_FOLDER: &str = "cell-cache/matplotlib";

/// The worker's working folder while it loads the libraries: empty, the
/// app's own, outside every project (review 3, blocker 1).
const START_FOLDER: &str = "cell-cache/start";

/// The settings folder beside `runtime_root`, made one real folder at a
/// time.
fn settings_folder(runtime_root: &Path) -> std::io::Result<PathBuf> {
    make_real_folder(data_folder(runtime_root)?, SETTINGS_FOLDER)
}

fn data_folder(runtime_root: &Path) -> std::io::Result<&Path> {
    runtime_root
        .parent()
        .ok_or_else(|| std::io::Error::other("the runtime has no data folder"))
}

/// The app's folders a worker starts with.
struct AppFolders {
    settings: PathBuf,
    /// The working folder while the libraries load; empty.
    start: PathBuf,
}

impl AppFolders {
    fn make(runtime_root: &Path) -> std::io::Result<Self> {
        let start = make_real_folder(data_folder(runtime_root)?, START_FOLDER)?;
        // Nothing writes there; anything found is not the app's, and is
        // never read by the start-up: refuse, and leave it be.
        if std::fs::read_dir(&start)?.next().is_some() {
            return Err(std::io::Error::other(format!(
                "{} is not empty",
                start.display()
            )));
        }
        Ok(AppFolders {
            settings: settings_folder(runtime_root)?,
            start,
        })
    }
}

/// A name no other run of any Signex on this machine gets: the app's
/// process id, a count and the time. Names a run's quarantine folder.
fn unique_name() -> String {
    use std::sync::atomic::AtomicU64;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    format!("{}-{n}-{nanos}", std::process::id())
}

/// Kill and reap `child`, and its job or group when it has one.
fn reap(child: &mut confine::Worker, guard: Option<&confine::Guard>) {
    if let Some(guard) = guard {
        guard.kill();
    }
    // Already gone is fine: it was killed or exited meanwhile.
    child.kill_and_wait();
}

fn failed(error: CellError) -> RunOutput {
    RunOutput {
        error: Some(error),
        ..RunOutput::default()
    }
}

fn worker_failed(problem: WorkerProblem) -> RunOutput {
    failed(CellError::Worker { problem })
}

/// How a worker that gave no answer ended: its status, the time the cell
/// had and how long it ran.
struct Ending {
    status: std::process::ExitStatus,
    seconds: u32,
    ran: Duration,
    /// The CPU it spent, user and system.
    cpu: Duration,
}

/// A worker that ended with no answer: past its CPU or memory limit, or
/// crashed.
fn ended_without_reply(
    ending: &Ending,
    stderr: &Arc<Mutex<Vec<u8>>>,
    limits: &CellLimits,
) -> RunOutput {
    let status = ending.status;
    if let Some(error) =
        confine::limit_error(status, limits, ending.seconds, ending.ran, ending.cpu)
    {
        return failed(error);
    }
    let kept = stderr.lock().unwrap_or_else(PoisonError::into_inner);
    let last = String::from_utf8_lossy(&kept)
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .to_string();
    worker_failed(WorkerProblem::Ended {
        status: status.to_string(),
        last,
    })
}

/// What a worker reply gives: its output held to `limits`, or why it is
/// refused (another protocol, or a reply a cell forged).
fn accept_reply(reply: WorkerReply, limits: &CellLimits) -> Result<RunOutput, WorkerProblem> {
    if reply.protocol != WORKER_PROTOCOL {
        return Err(WorkerProblem::OtherProtocol {
            found: reply.protocol,
            expected: WORKER_PROTOCOL,
        });
    }
    let mut output = reply.output;
    // A cell can forge the reply; a reason only the app makes (a sweep
    // finding, a limit) is not the worker's to send.
    if let Some(CellError::Worker { problem }) = &output.error
        && !problem.worker_may_send()
    {
        return Err(WorkerProblem::ForgedReply);
    }
    enforce_caps(&mut output, limits);
    Ok(output)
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
        over = Some((OutputLimitKind::Text, limits.text_bytes));
    }
    let figure_cap = usize::try_from(limits.figure_bytes).unwrap_or(usize::MAX);
    let before = output.figures.len();
    output
        .figures
        .retain(|figure: &Figure| figure.svg.len() <= figure_cap);
    if output.figures.len() < before {
        over = Some((OutputLimitKind::FigureSize, limits.figure_bytes));
    }
    let count = usize::try_from(limits.figures).unwrap_or(usize::MAX);
    if output.figures.len() > count {
        output.figures.truncate(count);
        over = Some((OutputLimitKind::FigureCount, u64::from(limits.figures)));
    }
    if let (Some((what, limit)), None) = (over, &output.error) {
        output.error = Some(CellError::Worker {
            problem: WorkerProblem::OutputLimit { what, limit },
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

    fn reply(protocol: u32, error: Option<CellError>) -> WorkerReply {
        WorkerReply {
            protocol,
            output: RunOutput {
                error,
                ..RunOutput::default()
            },
        }
    }

    /// A reply a cell wrote itself, naming a reason only the app makes, is
    /// its own problem, not a protocol mismatch between equal versions.
    #[test]
    fn a_forged_reply_is_not_a_protocol_mismatch() {
        let own = CellError::Worker {
            problem: WorkerProblem::OverQuota { mib: 1 },
        };
        assert_eq!(
            accept_reply(reply(WORKER_PROTOCOL, Some(own)), &limits()),
            Err(WorkerProblem::ForgedReply)
        );
        assert_eq!(
            accept_reply(reply(WORKER_PROTOCOL + 1, None), &limits()),
            Err(WorkerProblem::OtherProtocol {
                found: WORKER_PROTOCOL + 1,
                expected: WORKER_PROTOCOL,
            })
        );
        assert!(accept_reply(reply(WORKER_PROTOCOL, None), &limits()).is_ok());
    }

    #[test]
    fn printed_text_past_its_cap_is_cut_and_named() {
        let mut output = RunOutput {
            stdout: "ΔΔΔΔΔ".into(),
            ..RunOutput::default()
        };
        enforce_caps(&mut output, &limits());
        assert_eq!(output.stdout, "ΔΔΔΔ", "cut on a character");
        assert_eq!(
            output.error,
            Some(CellError::Worker {
                problem: WorkerProblem::OutputLimit {
                    what: OutputLimitKind::Text,
                    limit: 8
                }
            })
        );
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

    #[cfg(target_os = "linux")]
    fn run_in(project: &Path) -> RunOutput {
        let runner = ProcessRunner::new(missing_runtime(), CellLimits::DEFAULT, StopFlag::new());
        run_with(&runner, project)
    }

    fn run_with(runner: &ProcessRunner, project: &Path) -> RunOutput {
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

    fn worker_problem(output: &RunOutput) -> WorkerProblem {
        match &output.error {
            Some(CellError::Worker { problem }) => problem.clone(),
            other => panic!("not a worker problem: {other:?}"),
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
        assert!(
            matches!(worker_problem(&output), WorkerProblem::LinkedFolder { .. }),
            "{output:?}"
        );
        assert!(!outside.path().join("tmp").exists());
    }

    /// M2 (Caner, 2026-11-27, #3215): the one switch says Linux only, on
    /// every platform the test runs on.
    #[test]
    fn cells_run_only_where_the_os_confines_the_worker() {
        assert!(confine::cells_run_on("linux"));
        for os in ["windows", "macos", "freebsd", "ios", "android"] {
            assert!(!confine::cells_run_on(os), "{os}");
        }
        assert_eq!(
            confine::cells_run_here(),
            confine::cells_run_on(std::env::consts::OS)
        );
    }

    /// Review 2, minor 16: where the switch says no, the runner starts no
    /// worker and makes nothing; pinned on Linux too, by the runner's own
    /// copy of the switch.
    #[test]
    fn a_runner_where_cells_do_not_run_starts_no_worker() {
        let project = tempfile::tempdir().unwrap();
        let mut runner =
            ProcessRunner::new(missing_runtime(), CellLimits::DEFAULT, StopFlag::new());
        runner.confined_here = false;
        let output = run_with(&runner, project.path());
        assert_eq!(worker_problem(&output), WorkerProblem::NoConfinement);
        assert!(!project.path().join(".signex").exists(), "nothing made");
    }

    /// Review 2, minor 8: Matplotlib's settings folder is the app's, in the
    /// data folder beside the runtime, never the project's, and the same
    /// for every run (its font cache is built once).
    #[test]
    fn the_settings_folder_is_the_apps_and_outside_the_project() {
        let data = tempfile::tempdir().unwrap();
        let runtime = data.path().join("python-runtime");
        let first = settings_folder(&runtime).unwrap();
        let second = settings_folder(&runtime).unwrap();
        assert_eq!(first, second, "kept between runs");
        assert_eq!(first, data.path().join(SETTINGS_FOLDER));
        assert!(first.is_dir());
        assert!(!first.starts_with(&runtime), "not in the verified runtime");
    }

    /// Review 3, blocker 1: the worker loads its libraries in an empty
    /// folder of the app's, never in the project, so a `matplotlibrc` a
    /// received project ships is not read before the sandbox closes; a
    /// file found in that folder stops the run and is left where it is.
    #[test]
    fn the_worker_starts_in_an_empty_folder_outside_the_project() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let runtime = InstalledRuntime {
            root: data.path().join("python-runtime"),
            ..missing_runtime()
        };
        let runner = ProcessRunner::new(runtime, CellLimits::DEFAULT, StopFlag::new());
        let folders = AppFolders::make(&runner.runtime.root).unwrap();
        let command = runner.command(project.path(), &folders, 5);
        assert_eq!(command.get_current_dir(), Some(folders.start.as_path()));
        // One malloc arena: 64 threads fit the 1 GiB address space.
        let arena = command
            .get_envs()
            .find(|(key, _)| *key == "MALLOC_ARENA_MAX")
            .and_then(|(_, value)| value);
        assert_eq!(arena, Some(std::ffi::OsStr::new("1")));
        assert!(!folders.start.starts_with(project.path()));
        assert_ne!(folders.start, folders.settings);
        let planted = folders.start.join("matplotlibrc");
        std::fs::write(&planted, "axes.prop_cycle: x\n").unwrap();
        assert!(AppFolders::make(&runner.runtime.root).is_err());
        assert!(planted.exists(), "never removed");
    }

    /// The settings folder is never reached through a link planted in the
    /// data folder.
    #[cfg(unix)]
    #[test]
    fn the_settings_folder_is_not_made_through_a_link() {
        let data = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), data.path().join("cell-cache")).unwrap();
        assert!(settings_folder(&data.path().join("python-runtime")).is_err());
        assert!(!elsewhere.path().join("matplotlib").exists());
    }

    /// Review 2, major 2: a run whose worker never started still has its
    /// folders swept: a Signex document that appeared in
    /// `notebook/cell-output/` is
    /// moved to the quarantine (never deleted) and fails the cell; a file
    /// the runner protects stays where it is.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_a_run_leaves_in_the_cell_folders_is_swept() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("notebook/cell-output")).unwrap();
        // The worker of a missing runtime does not start; a planted file
        // made "during" the run stands in for a cell's.
        let open = project.path().join("notebook/cell-output/power.snxnbk");
        // A data folder the settings folder can be made in.
        let data = tempfile::tempdir().unwrap();
        let runtime = InstalledRuntime {
            root: data.path().join("python-runtime"),
            ..missing_runtime()
        };
        let runner = ProcessRunner::new(runtime, CellLimits::DEFAULT, StopFlag::new())
            .protecting([open.clone()]);
        let before = sweep::look(project.path());
        std::fs::write(project.path().join("notebook/cell-output/x.snxsch"), "x").unwrap();
        std::fs::write(&open, "= Power\n").unwrap();
        let protected = runner.protected_now(project.path());
        let swept = sweep::sweep(project.path(), &before, before.bytes, "run-1", &protected);
        assert!(
            matches!(&swept, Some(WorkerProblem::Planted { moved, .. }) if moved.len() == 1),
            "{swept:?}"
        );
        assert!(
            !project
                .path()
                .join("notebook/cell-output/x.snxsch")
                .exists()
        );
        let kept = project
            .path()
            .join(".signex/quarantine/run-1/notebook/cell-output/x.snxsch");
        assert_eq!(
            std::fs::read_to_string(kept).unwrap(),
            "x",
            "moved, not lost"
        );
        assert!(open.exists(), "the app's open file is never moved");
        let output = run_with(&runner, project.path());
        assert!(
            matches!(worker_problem(&output), WorkerProblem::DidNotStart { .. }),
            "{output:?}"
        );
    }

    /// Caner, 2026-11-28: a run makes `notebook/cell-output/` (Landlock
    /// opens only a folder that is there), one real folder at a time.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_run_makes_the_folder_a_cell_writes_in() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("notebook")).unwrap();
        let data = tempfile::tempdir().unwrap();
        let runtime = InstalledRuntime {
            root: data.path().join("python-runtime"),
            ..missing_runtime()
        };
        let runner = ProcessRunner::new(runtime, CellLimits::DEFAULT, StopFlag::new());
        let output = run_with(&runner, project.path());
        assert!(
            matches!(worker_problem(&output), WorkerProblem::DidNotStart { .. }),
            "{output:?}"
        );
        assert!(project.path().join(CELL_OUTPUT_DIR).is_dir());
        assert!(project.path().join(SCRATCH).is_dir());
    }

    /// Review of the 2026-11-28 rulings, minor 3: each cell checks the
    /// helper files against those the run was allowed with; one an earlier
    /// cell wrote (or a pull changed) stops the next cell, named.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_helper_changed_between_cells_stops_the_next_cell() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("notebook/cell-output")).unwrap();
        let data = tempfile::tempdir().unwrap();
        let runtime = InstalledRuntime {
            root: data.path().join("python-runtime"),
            ..missing_runtime()
        };
        let allowed = signex_notebook::cell::helpers_hash(&[]);
        let runner = ProcessRunner::new(runtime, CellLimits::DEFAULT, StopFlag::new())
            .approving_helpers(allowed);
        let first = run_with(&runner, project.path());
        assert!(
            matches!(worker_problem(&first), WorkerProblem::DidNotStart { .. }),
            "the helpers it was allowed with: on to the worker ({first:?})"
        );
        std::fs::write(project.path().join("notebook/cell-output/h.py"), "x = 1\n").unwrap();
        let second = run_with(&runner, project.path());
        assert_eq!(worker_problem(&second), WorkerProblem::HelpersChanged);
    }
}
