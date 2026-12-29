//! One `library` run of a converter (contract §2.2, §3): run it through its
//! port (`app/converter_port.rs`), read its progress as it comes, stop it
//! when it goes silent or is cancelled, and map its summary and exit code.
//! Blocking; call from `spawn_blocking`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use signex_library::ports::{ConversionEnd, ConverterLine};

use super::confine::{ConfineError, confine};
use super::error::ImportError;
use super::events::{ExitKind, ProgressEvent, StreamFold, Summary};
use super::output::{ClaimedOutput, Held, claim_output};
use super::report::{ImportReport, read_report};
use super::run_state::JobStage;
use crate::app::converter_port::{ConverterAccess, ConverterAsk};
use crate::io_ports::TimeLimit;

/// How long a run may go without an event before it is stopped (§3.1).
pub const SILENCE_LIMIT: Duration = Duration::from_secs(120);

/// How long `describe` may take.
pub const DESCRIBE_TIMEOUT: Duration = Duration::from_secs(30);

/// Bound on everything a `library` run may print on stdout.
const RUN_STDOUT_CAP: usize = 256 << 20;

/// Bound on what `describe` may print.
const DESCRIBE_STDOUT_CAP: usize = 1 << 20;

/// What a `describe` run may write: a name that is no folder, since it
/// writes nothing. Being relative, it leaves the run in the temp folder.
pub(crate) const DESCRIBE_FOLDER: &str = "describe";

/// The program to run and what goes before the contract's own arguments
/// (nothing for an installed converter; the script for a test's `sh`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConverterCommand {
    pub program: PathBuf,
    pub leading_args: Vec<OsString>,
}

impl ConverterCommand {
    pub fn new(program: PathBuf) -> Self {
        Self {
            program,
            leading_args: Vec::new(),
        }
    }
}

/// `--models`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelsMode {
    #[default]
    Include,
    Skip,
}

/// What the run is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    /// `--dry-run`: only the report is written, for the preview.
    Preview,
    /// A new library in an absent or empty folder.
    Import,
    /// A new library written for the drawn preview (#3171) into a staging
    /// folder the run creates beside the target; Import later moves it
    /// into place (`staging`). Run without `--dry-run`, like an import.
    Stage,
    /// `--update` over a library this converter wrote from the same source.
    Update,
}

impl RunMode {
    /// A run for step 2's preview: a dry run, or a staged library.
    pub fn is_preview(self) -> bool {
        matches!(self, Self::Preview | Self::Stage)
    }
}

/// One `library` invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryRunRequest {
    pub inputs: Vec<PathBuf>,
    pub output: PathBuf,
    pub name: Option<String>,
    /// A file path, a connection string or a CSV folder, passed as given.
    pub db: Option<String>,
    pub search_paths: Vec<PathBuf>,
    pub models: ModelsMode,
    pub mode: RunMode,
}

impl LibraryRunRequest {
    /// Refuse a relative input or folder: an absolute path can never be
    /// taken for an option.
    pub fn validate(&self) -> Result<(), ImportError> {
        let paths = self
            .inputs
            .iter()
            .chain(&self.search_paths)
            .chain(std::iter::once(&self.output));
        for path in paths {
            if !path.is_absolute() {
                return Err(ImportError::PathNotAbsolute { path: path.clone() });
            }
        }
        Ok(())
    }

    /// The contract arguments, after `library`. Every value is joined to
    /// its option (`--db=<v>`), so a value starting with `-` is never read
    /// as an option.
    pub fn args(&self) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec!["library".into()];
        args.extend(self.inputs.iter().map(OsString::from));
        args.push(joined("--output", self.output.as_os_str()));
        if let Some(name) = &self.name {
            args.push(joined("--name", name.as_ref()));
        }
        if let Some(db) = &self.db {
            args.push(joined("--db", db.as_ref()));
        }
        for dir in &self.search_paths {
            args.push(joined("--search-path", dir.as_os_str()));
        }
        args.push(match self.models {
            ModelsMode::Include => "--models=include".into(),
            ModelsMode::Skip => "--models=skip".into(),
        });
        match self.mode {
            RunMode::Preview => args.push("--dry-run".into()),
            RunMode::Update => args.push("--update".into()),
            RunMode::Import | RunMode::Stage => {}
        }
        args.push("--progress".into());
        args
    }
}

/// `--option=value`.
fn joined(option: &str, value: &std::ffi::OsStr) -> OsString {
    let mut arg = OsString::from(option);
    arg.push("=");
    arg.push(value);
    arg
}

/// The timing rules of a run; tests shorten them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunLimits {
    pub silence: Duration,
    /// How often the run checks for cancel and silence.
    pub poll: Duration,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            silence: SILENCE_LIMIT,
            poll: Duration::from_millis(50),
        }
    }
}

/// A run that wrote a library (exit 0 or 2), or a preview's report.
#[derive(Debug, Clone, PartialEq)]
pub struct RunOutcome {
    pub exit: ExitKind,
    pub summary: Summary,
    /// The library folder, confined to the output (`None` for a preview).
    pub library: Option<PathBuf>,
    pub report: Option<ImportReport>,
    /// Why the report could not be read, when it could not.
    pub report_problem: Option<String>,
    pub stderr_tail: String,
}

/// A run that did not produce a usable library.
#[derive(Debug, Clone, PartialEq)]
pub struct RunFailure {
    /// Boxed so the failure stays small: a `Result` carrying it is returned
    /// along every step of a run.
    pub error: Box<ImportError>,
    /// The report, when the run got far enough to write one.
    pub report: Option<Box<ImportReport>>,
    pub stderr_tail: String,
    /// Nothing the run wrote into the output folder is left: a folder it
    /// created was removed, an empty one it adopted was emptied.
    pub removed_output: bool,
    /// For an update over a clean tree: whether the tree was put back to
    /// its last import.
    pub restored: Option<Result<(), String>>,
    /// Refused before the converter started, so nothing on disk changed.
    pub refused: bool,
    /// An Import of a staged preview (#3171) stopped before the library
    /// was moved: the staging folder is whole, so Import can be tried again.
    pub preview_kept: bool,
}

impl RunFailure {
    pub fn new(error: ImportError) -> Self {
        Self {
            error: Box::new(error),
            report: None,
            stderr_tail: String::new(),
            removed_output: false,
            restored: None,
            refused: false,
            preview_kept: false,
        }
    }

    /// A refusal before the converter started: nothing was written.
    pub fn refused(error: ImportError) -> Self {
        Self {
            refused: true,
            ..Self::new(error)
        }
    }
}

/// Run the converter's `library` command. `on_event` sees every progress
/// event as it arrives. A new import or a dry run takes `--output`
/// ([`claim_output`]) and, when it fails, is cancelled or goes silent,
/// removes what it created there; an update's folder is never removed.
/// `stage` is settling while a failed run removes what it wrote, so quit
/// waits for that cleanup to end.
pub(crate) fn run_library_in(
    converter: &ConverterAccess,
    command: &ConverterCommand,
    request: &LibraryRunRequest,
    limits: RunLimits,
    cancel: &AtomicBool,
    stage: &JobStage,
    on_event: &mut dyn FnMut(&ProgressEvent),
) -> Result<RunOutcome, RunFailure> {
    run_library_claimed(converter, command, request, limits, cancel, stage, on_event)
        .map(|(run, _)| run)
}

/// [`run_library_in`], also returning how the run took its output folder,
/// so a staged preview can later be discarded through it.
pub(crate) fn run_library_claimed(
    converter: &ConverterAccess,
    command: &ConverterCommand,
    request: &LibraryRunRequest,
    limits: RunLimits,
    cancel: &AtomicBool,
    stage: &JobStage,
    on_event: &mut dyn FnMut(&ProgressEvent),
) -> Result<(RunOutcome, ClaimedOutput), RunFailure> {
    request.validate().map_err(RunFailure::refused)?;
    let claimed = claim_output(request).map_err(RunFailure::refused)?;
    let streamed = stream_run(converter, command, request, limits, cancel, on_event);
    match streamed.and_then(|finished| finish(request, finished)) {
        Ok(run) => Ok((run, claimed)),
        Err(mut failure) => {
            // A large folder takes a while to remove; quit cut short would
            // leave half of it, which the next run refuses as not empty.
            if claimed.held != Held::NotOwned {
                stage.settling();
            }
            failure.removed_output = claimed.release_after_failure();
            Err(failure)
        }
    }
}

/// A run whose process ended on its own.
struct Finished {
    end: ConversionEnd,
    summary: Option<Summary>,
}

/// The working directory a converter runs in: the output's parent when it
/// exists, else the system temp folder. Never the app's own cwd.
pub fn neutral_dir(output: Option<&Path>) -> PathBuf {
    output
        .and_then(Path::parent)
        .filter(|dir| dir.is_absolute() && dir.is_dir())
        .map_or_else(std::env::temp_dir, Path::to_path_buf)
}

/// Run the converter, handing each event on. The port counts any line as
/// life; the silence rule counts events only (contract §3.1), so it is kept
/// here.
fn stream_run(
    converter: &ConverterAccess,
    command: &ConverterCommand,
    request: &LibraryRunRequest,
    limits: RunLimits,
    cancel: &AtomicBool,
    on_event: &mut dyn FnMut(&ProgressEvent),
) -> Result<Finished, RunFailure> {
    let ask = ConverterAsk {
        program: command.program.clone(),
        args: [command.leading_args.clone(), request.args()].concat(),
        output: request.output.clone(),
        silence: limits.silence,
        stdout_cap: RUN_STDOUT_CAP,
        poll: limits.poll,
    };
    let mut fold = StreamFold::default();
    let mut quiet = TimeLimit::starting(limits.silence);
    let end = converter.run(ask, &mut |line| {
        if let Some(line) = line {
            let (was_event, event) = fold.take(line);
            if was_event {
                quiet = TimeLimit::starting(limits.silence);
            }
            if let Some(event) = event {
                on_event(&event);
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Some(ImportError::Cancelled);
        }
        quiet.left().is_zero().then_some(ImportError::Silent {
            seconds: limits.silence.as_secs(),
        })
    });
    Ok(Finished {
        end: end.map_err(RunFailure::new)?,
        summary: fold.into_summary(),
    })
}

/// Map exit code and summary (§3.3), then confine and read what it names.
fn finish(request: &LibraryRunRequest, finished: Finished) -> Result<RunOutcome, RunFailure> {
    let Finished { end, summary } = finished;
    let ConversionEnd {
        code,
        status,
        stderr_tail,
        output_held: _,
    } = end;
    let fail = |error: ImportError, report: Option<ImportReport>| RunFailure {
        error: Box::new(error),
        report: report.map(Box::new),
        stderr_tail: stderr_tail.clone(),
        removed_output: false,
        restored: None,
        refused: false,
        preview_kept: false,
    };
    let Some(summary) = summary else {
        return Err(fail(
            ImportError::NoSummary {
                status,
                stderr: stderr_tail.trim().to_string(),
            },
            None,
        ));
    };
    let exit = match (code, summary.exit, summary.ok) {
        (Some(0), ExitKind::Ok, true) => ExitKind::Ok,
        (Some(2), ExitKind::Partial, true) => ExitKind::Partial,
        (_, ExitKind::Failed, _) | (Some(1), _, _) | (_, _, false) => {
            let report =
                confined_report(&summary, &request.output).and_then(|p| read_report(&p).ok());
            let message = summary.error.clone().unwrap_or(status);
            return Err(fail(ImportError::ConverterFailed { message }, report));
        }
        (code, exit, _) => {
            return Err(fail(
                ImportError::ExitMismatch {
                    code: code.map_or(status, |c| c.to_string()),
                    exit: format!("{exit:?}").to_lowercase(),
                },
                None,
            ));
        }
    };
    let library = match (&summary.library, request.mode) {
        (_, RunMode::Preview) => None,
        (Some(reported), _) => {
            let library = confine_reported(reported, &request.output).map_err(|e| fail(e, None))?;
            if !same_folder(&library, &request.output) {
                return Err(fail(
                    ImportError::LibraryNotOutput {
                        library,
                        output: request.output.clone(),
                    },
                    None,
                ));
            }
            Some(library)
        }
        (None, _) => {
            return Err(fail(
                ImportError::NoLibraryFile {
                    dir: request.output.clone(),
                },
                None,
            ));
        }
    };
    let (report, report_problem) = match &summary.report {
        None => (None, Some("the summary names no report".to_string())),
        Some(reported) => match confine_reported(reported, &request.output) {
            Err(e) => return Err(fail(e, None)),
            Ok(path) => match read_report(&path) {
                Ok(report) => (Some(report), None),
                Err(why) => (None, Some(why)),
            },
        },
    };
    Ok(RunOutcome {
        exit,
        summary,
        library,
        report,
        report_problem,
        stderr_tail,
    })
}

/// The library is `--output` itself, so the folder checked before an
/// update is the one committed after it.
fn same_folder(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn confine_reported(reported: &Path, output: &Path) -> Result<PathBuf, ImportError> {
    confine(reported, output).map_err(|e| match e {
        ConfineError::Outside => ImportError::PathOutside {
            path: reported.to_path_buf(),
            output: output.to_path_buf(),
        },
        ConfineError::Unreadable { joined, error } => ImportError::PathUnreadable {
            path: joined,
            detail: error.to_string(),
        },
    })
}

fn confined_report(summary: &Summary, output: &Path) -> Option<PathBuf> {
    confine(summary.report.as_deref()?, output).ok()
}

/// Run `describe --json` and parse it. A run past `timeout` is stopped, and
/// one that left a process holding its output has not answered.
pub(crate) fn run_describe(
    access: &ConverterAccess,
    command: &ConverterCommand,
    converter: &str,
    timeout: Duration,
) -> Result<super::describe::ConverterDescription, ImportError> {
    use super::describe::{DescribeError, parse_describe};
    let failed = |detail: String| ImportError::DescribeFailed {
        converter: converter.to_string(),
        detail,
    };
    let no_answer = || failed(format!("no answer after {} s", timeout.as_secs()));
    let describe = vec!["describe".into(), "--json".into()];
    let ask = ConverterAsk {
        program: command.program.clone(),
        args: [command.leading_args.clone(), describe].concat(),
        output: DESCRIBE_FOLDER.into(),
        silence: timeout,
        stdout_cap: DESCRIBE_STDOUT_CAP,
        poll: Duration::from_millis(20),
    };
    let limit = TimeLimit::starting(timeout);
    let mut text = String::new();
    let end = access
        .run(ask, &mut |line| match line {
            Some(ConverterLine::Oversized(len)) => Some(failed(format!("a {len}-byte line"))),
            Some(ConverterLine::Text(line)) => {
                text.push_str(&line);
                limit.left().is_zero().then(no_answer)
            }
            None => limit.left().is_zero().then(no_answer),
        })
        .map_err(|error| match error {
            ImportError::Silent { .. } => no_answer(),
            ImportError::WaitFailed { detail } => failed(detail),
            other => other,
        })?;
    if end.output_held {
        return Err(failed(
            "it ended, but a process it started still holds its output".into(),
        ));
    }
    if end.code != Some(0) {
        let said = format!("{} {}", end.status, end.stderr_tail.trim());
        return Err(failed(said));
    }
    parse_describe(&text).map_err(|e| match e {
        DescribeError::Malformed(why) => failed(why),
        DescribeError::UnsupportedContract(contract) => ImportError::UnsupportedContract {
            converter: converter.to_string(),
            contract,
        },
    })
}
