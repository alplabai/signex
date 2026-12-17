//! The usage text and the ways a command line can be wrong.

use std::fmt;

pub const USAGE: &str = "\
signex-batch: ERC and exports for CI, without a window

USAGE:
    signex-batch erc <project.snxprj> [--format text|json] [--out FILE]
                 [--fail-on error|warning]
    signex-batch bom <project.snxprj> [--format csv|html|xlsx] [--variant NAME] [--out FILE]
    signex-batch pdf <project.snxprj> --out FILE [--pages PAGES] [--variant NAME]
    signex-batch netlist <project.snxprj> [--format net|listing] [--out FILE]
    signex-batch outjob <project.snxprj> <job.snxout> [--out DIR] [--format text|json]
    signex-batch --help

--out is required for binary output (pdf, bom --format xlsx); text goes to
standard output without it. PAGES is all, current, or numbers and ranges such
as 1-2,4. Dates print in UTC; set SOURCE_DATE_EPOCH to pin them.

The bom fills its price, lifecycle and library name columns from the libraries
the project declares. Prices are the ones those library files already cache:
nothing is fetched from a distributor and no library server is reached, so a
library that lives on a library server is skipped with a note and its parts stay
blank. The netlist has no variants, so netlist refuses --variant.

outjob runs the Export Job <job.snxout>, which must be in the project's folder,
as the app's Run does with nobody to ask: its default profile, its variant, its
Validate (ERC, DRC for a board output, and the BOM checks) and its Package. It
writes the schematic outputs (schematic_pdf, schematic_png, bom, netlist) and
the board outputs (gerber, nc_drill, test_points, ipc2581, odb, pick_and_place,
from the project's saved board) into an empty or new
folder inside the project: the job's own folder, or DIR. The release folder, the
group folders and the zip of the profile are made; the folder a release run
writes is the first free `<name>`, `<name>-2`, ... `<name>-99`. Nothing is
deleted, the job file is never written and its history is not kept. A job that
asks for a kind it does not write (step, assembly_pdf) is refused by name with
nothing written (exit 1). A DRC rule that measures part bodies reads the 3D
models of the libraries the project declares, as the app does; a model that
cannot be read is said, and that part's stored height is used. With Validate
off, DRC does not run. A profile with
clear_folder is refused (exit 2): it needs the app's written-list. A Validate
that asks (on_errors or on_warnings = ask) stops. --format json prints the same
report the app answers `run_output_job` with.

EXIT CODES:
    0   clean
    1   unwaived ERC errors (or warnings with --fail-on warning), or an export refused
    2   usage error or unreadable project
";

/// Why a command line was not accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageError {
    /// `--help` or `-h`: not a fault, the caller prints the usage and exits 0.
    HelpRequested,
    /// No subcommand was given.
    NoCommand,
    UnknownCommand(String),
    UnknownOption {
        command: &'static str,
        option: String,
    },
    MissingProject {
        command: &'static str,
    },
    UnexpectedArgument {
        command: &'static str,
        argument: String,
    },
    /// `outjob` was given a project and no Export Job.
    MissingJob {
        command: &'static str,
    },
    MissingValue {
        option: &'static str,
    },
    BadValue {
        option: &'static str,
        value: String,
        expected: String,
    },
    DuplicateOption {
        option: &'static str,
    },
    /// An argument that is not valid Unicode (shown lossily here).
    NotUnicode(String),
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HelpRequested => write!(f, "help requested"),
            Self::NoCommand => write!(f, "no subcommand given"),
            Self::UnknownCommand(name) => write!(f, "unknown subcommand `{name}`"),
            Self::UnknownOption { command, option } => {
                write!(f, "`{command}` has no option `{option}`")
            }
            Self::MissingProject { command } => {
                write!(f, "`{command}` needs a project file (<project.snxprj>)")
            }
            Self::UnexpectedArgument { command, argument } => {
                write!(f, "`{command}` takes one project, not also `{argument}`")
            }
            Self::MissingJob { command } => {
                write!(f, "`{command}` needs an Export Job file (<job.snxout>)")
            }
            Self::MissingValue { option } => write!(f, "`{option}` needs a value"),
            Self::BadValue {
                option,
                value,
                expected,
            } => write!(f, "`{option}` is `{value}`; expected {expected}"),
            Self::DuplicateOption { option } => write!(f, "`{option}` is given twice"),
            Self::NotUnicode(argument) => {
                write!(f, "argument `{argument}` is not valid Unicode text")
            }
        }
    }
}

impl std::error::Error for UsageError {}
