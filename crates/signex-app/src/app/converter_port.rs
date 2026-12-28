//! Library converter runs through the `ForeignConverter` port: admitted on
//! the update thread for the person in the window and one output folder, and
//! run on a worker, which reads the converter's lines as they come.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use signex_commands::admission::Subject;
use signex_io::StoreKey;
use signex_library::ports::{ConversionEnd, ConverterFailure, ConverterLine, ConverterRun};

use super::Signex;
use super::core::ports::admission::{Admission, Admitted};
use super::core::ports::effect::{Effect, EffectResult, InstalledPorts};
use super::folder_export::named_key;
use super::picked_file::ports_of;
use super::root_binding::{NoEffectAnswer, perform_here};
use crate::io_ports::worker::with_side_jobs;
use crate::library_import::error::ImportError;
use crate::library_import::run::neutral_dir;

/// Leave to run converters that write one folder, handed to a job.
pub(crate) struct ConverterAccess {
    output: PathBuf,
    grant: Result<Grant, String>,
}

struct Grant {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    output: StoreKey,
}

/// One converter run to ask for.
pub(crate) struct ConverterAsk {
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<OsString>,
    /// The folder it writes; it runs in the folder that one lies in.
    pub(crate) output: PathBuf,
    pub(crate) silence: Duration,
    pub(crate) stdout_cap: usize,
    /// How often the caller is asked whether to stop it.
    pub(crate) poll: Duration,
}

/// What the caller is asked after each line, and after each quiet `poll`:
/// why the run is to be stopped, if it is.
pub(crate) type OnTurn<'a> = dyn FnMut(Option<ConverterLine>) -> Option<ImportError> + 'a;

type Answered = Result<Result<EffectResult, NoEffectAnswer>, String>;

/// The leave of the person in the window, whose dialog this is.
pub(crate) fn converter_access(app: &Signex, output: &Path) -> ConverterAccess {
    let admission = &app.document_state.admission;
    ConverterAccess {
        output: output.to_path_buf(),
        grant: grant(admission, &app.window_subject(), ports_of(app), output),
    }
}

fn grant(
    admission: &Admission,
    subject: &Subject,
    ports: Option<Arc<InstalledPorts>>,
    output: &Path,
) -> Result<Grant, String> {
    let ports = ports.ok_or("no ports are installed")?;
    let output = named_key(output).ok_or("no store key names its output folder")?;
    let admitted = admission
        .admit_converter(subject, output.clone())
        .map_err(|refused| refused.to_string())?;
    Ok(Grant {
        ports,
        admitted,
        output,
    })
}

impl ConverterAccess {
    /// The folder the converter may write.
    pub(crate) fn output(&self) -> &Path {
        &self.output
    }

    /// Run one converter to its end; blocking. A converter that ended by
    /// itself just as `on_turn` gave up on it has ended well; one the person
    /// cancelled has not.
    pub(crate) fn run(
        &self,
        request: ConverterAsk,
        on_turn: &mut OnTurn<'_>,
    ) -> Result<ConversionEnd, ImportError> {
        let program = request.program.clone();
        let seconds = request.silence.as_secs();
        let mut stopped = None;
        let ended = match &self.grant {
            Ok(grant) => grant.converted(request, on_turn, &mut stopped),
            Err(why) => Err(ConverterFailure::NotStarted(why.clone())),
        };
        if stopped == Some(ImportError::Cancelled) {
            return Err(ImportError::Cancelled);
        }
        ended.map_err(|failure| match failure {
            ConverterFailure::Cancelled => stopped.unwrap_or(ImportError::Cancelled),
            ConverterFailure::Silent => stopped.unwrap_or(ImportError::Silent { seconds }),
            ConverterFailure::NotStarted(detail) => ImportError::StartFailed { program, detail },
            ConverterFailure::Lost(detail) => ImportError::WaitFailed { detail },
            other => ImportError::StartFailed {
                program,
                detail: format!("{other:?}"),
            },
        })
    }
}

impl Grant {
    /// The effect is performed beside this thread, which hears the lines
    /// until the port closes them. The first reason to stop goes to `stopped`.
    fn converted(
        &self,
        request: ConverterAsk,
        on_turn: &mut OnTurn<'_>,
        stopped: &mut Option<ImportError>,
    ) -> Result<ConversionEnd, ConverterFailure> {
        let cwd = neutral_dir(Some(&request.output));
        let cancel = Arc::new(AtomicBool::new(false));
        let (lines, heard) = channel();
        let issued = Effect::RunConverter(ConverterRun {
            output: self.output.clone(),
            program: request.program,
            args: request.args,
            folder: cwd,
            silence: request.silence,
            stdout_cap: request.stdout_cap,
            cancel: Arc::clone(&cancel),
            lines,
        })
        .issue(&self.admitted)
        .map_err(|refused| ConverterFailure::NotStarted(refused.to_string()))?;
        let answers = Mutex::new(Vec::new());
        with_side_jobs(|side| {
            side.spawn(&answers, move || perform_here(&self.ports, issued));
            loop {
                let line = match heard.recv_timeout(request.poll) {
                    Ok(line) => Some(line),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if let Some(why) = on_turn(line) {
                    stopped.get_or_insert(why);
                    cancel.store(true, Ordering::Relaxed);
                }
            }
        });
        let answers = answers.into_inner().unwrap_or_else(PoisonError::into_inner);
        ended(answers.into_iter().next())
    }
}

/// How the run ended, by the port's answer; `None` when the system refused
/// it a thread.
fn ended(answer: Option<Answered>) -> Result<ConversionEnd, ConverterFailure> {
    let not_started = |why: &str| Err(ConverterFailure::NotStarted(why.into()));
    match answer {
        Some(Ok(Ok(EffectResult::ConverterEnded(ended)))) => ended,
        Some(Ok(Ok(EffectResult::Unsupported(_)))) => {
            not_started("no converter runner is installed")
        }
        Some(Ok(Ok(_))) => Err(ConverterFailure::Lost("another effect was answered".into())),
        Some(Ok(Err(lost))) => Err(ConverterFailure::Lost(lost.to_string())),
        Some(Err(why)) => Err(ConverterFailure::Lost(why)),
        None => not_started("the system refused it a thread"),
    }
}

/// The leave a person gets, over the native ports, with no app.
#[cfg(test)]
pub(crate) fn person_access(output: &Path) -> ConverterAccess {
    let (membership, person) = signex_commands::admission::unrestricted();
    let admission = Admission::desktop(membership).0;
    let ports = InstalledPorts::install(crate::configure::native::native_ports());
    ConverterAccess {
        output: output.to_path_buf(),
        grant: grant(
            &admission,
            &Subject::person(person),
            ports.ok().map(Arc::new),
            output,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each output the dialog accepts today is granted, one with `..` too.
    #[test]
    fn a_person_may_run_a_converter_into_any_full_path() {
        let folder = std::env::temp_dir();
        for output in [folder.join("P"), folder.join("a").join("..").join("P")] {
            let access = person_access(&output);
            assert_eq!(access.grant.err(), None, "{}", output.display());
        }
    }

    /// An answer that is not a run's end is a failure the import shows.
    #[test]
    fn an_answer_that_never_comes_is_a_failure() {
        assert!(matches!(ended(None), Err(ConverterFailure::NotStarted(_))));
        assert!(matches!(
            ended(Some(Err("it panicked".into()))),
            Err(ConverterFailure::Lost(why)) if why == "it panicked"
        ));
    }
}
