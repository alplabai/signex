//! What a run hands back to the binary, and the one entry that runs a
//! parsed command.

use crate::args::Command;
use crate::bom::run_bom;
use crate::erc::run_erc;
use crate::exit::ExitStatus;
use crate::files::ProjectFiles;
use crate::netlist::run_netlist;
use crate::out_guard::refuse_overwrite;
use crate::outjob::run_outjob;
use crate::pdf::run_pdf;
use crate::project::read_project;

/// The end of a run: the exit status, what goes to standard output, and the
/// lines for standard error. The library prints nothing; the binary does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub status: ExitStatus,
    /// The report, when it is not written to `--out`.
    pub stdout: Vec<u8>,
    /// Notes and the reason for a failed run, one per line.
    pub stderr: Vec<String>,
}

impl Outcome {
    /// A run that could not be done, for `message`.
    pub(crate) fn usage(message: String) -> Self {
        Self::usage_with(vec![format!("signex-batch: {message}")])
    }

    /// A run that could not be done, for the reasons in `notes`.
    pub(crate) fn usage_with(notes: Vec<String>) -> Self {
        Self {
            status: ExitStatus::Usage,
            stdout: Vec::new(),
            stderr: notes,
        }
    }

    /// An export the GUI refuses too (exit 1): nothing was written, and
    /// `notes` end with the reason.
    pub(crate) fn refused(notes: Vec<String>) -> Self {
        Self {
            status: ExitStatus::Failed,
            stdout: Vec::new(),
            stderr: notes,
        }
    }
}

/// Run `command`, reading and writing files through `files`.
///
/// An `--out` that is the project file or one of its sheets is refused first
/// (exit 2): the report would replace the design. For `outjob` that is the
/// folder it would write into. The project and its sheets are read once, here,
/// and the guard and the subcommand both use that read.
pub fn run(command: &Command, files: &dyn ProjectFiles) -> Outcome {
    let (project, out) = match command {
        Command::Erc(args) => (&args.project, &args.out),
        Command::Bom(args) => (&args.project, &args.out),
        Command::Pdf(args) => (&args.project, &args.out),
        Command::Netlist(args) => (&args.project, &args.out),
        Command::Outjob(args) => (&args.project, &args.out),
    };
    let read = read_project(files, project);
    if let Some(refusal) = refuse_overwrite(project, out.as_deref(), files, &read) {
        return refusal;
    }
    match command {
        Command::Erc(args) => run_erc(args, files, read),
        Command::Bom(args) => run_bom(args, files, read),
        Command::Pdf(args) => run_pdf(args, files, read),
        Command::Netlist(args) => run_netlist(args, files, read),
        Command::Outjob(args) => run_outjob(args, files, read),
    }
}
