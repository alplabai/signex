//! What a run hands back to the binary, and the one entry that runs a
//! parsed command.

use crate::args::Command;
use crate::erc::run_erc;
use crate::exit::ExitStatus;
use crate::files::ProjectFiles;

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
}

/// Run `command`, reading and writing files through `files`.
pub fn run(command: &Command, files: &dyn ProjectFiles) -> Outcome {
    match command {
        Command::Erc(args) => run_erc(args, files),
        Command::Bom(_) => not_implemented("bom"),
        Command::Pdf(_) => not_implemented("pdf"),
        Command::Netlist(_) => not_implemented("netlist"),
    }
}

fn not_implemented(name: &str) -> Outcome {
    Outcome::usage(format!("`{name}` is not implemented yet"))
}
