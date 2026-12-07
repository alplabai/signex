//! The usage text and the ways a command line can be wrong.

use std::fmt;

pub const USAGE: &str = "\
signex-batch: ERC and exports for CI, without a window

USAGE:
    signex-batch erc <project.snxprj> [--format text|json] [--out FILE]
                 [--fail-on error|warning]
    signex-batch bom <project.snxprj> [--format csv|html|xlsx] [--variant NAME] [--out PATH]
    signex-batch pdf <project.snxprj> [--pages PAGES] [--variant NAME] [--out PATH]
    signex-batch netlist <project.snxprj> [--format listing|net] [--variant NAME] [--out PATH]
    signex-batch --help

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
            Self::MissingValue { option } => write!(f, "`{option}` needs a value"),
            Self::BadValue {
                option,
                value,
                expected,
            } => write!(f, "`{option}` is `{value}`; expected {expected}"),
            Self::DuplicateOption { option } => write!(f, "`{option}` is given twice"),
        }
    }
}

impl std::error::Error for UsageError {}
