//! The typed arguments of each subcommand.

use std::path::PathBuf;

/// One parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Erc(ErcArgs),
    Bom(BomArgs),
    Pdf(PdfArgs),
    Netlist(NetlistArgs),
    Outjob(OutjobArgs),
}

/// How the run's summary is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutjobFormat {
    #[default]
    Text,
    Json,
}

/// `outjob <project.snxprj> <job.snxout> [--out DIR] [--format text|json]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutjobArgs {
    pub project: PathBuf,
    /// The Export Job file, which must be in the project's folder.
    pub job: PathBuf,
    /// The folder the files go to instead of the job's own; it must be inside
    /// the project folder.
    pub out: Option<PathBuf>,
    pub format: OutjobFormat,
}

/// How the ERC report is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ErcFormat {
    #[default]
    Text,
    Json,
}

/// The lowest unwaived severity that makes `erc` fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FailOn {
    #[default]
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErcArgs {
    pub project: PathBuf,
    pub format: ErcFormat,
    pub out: Option<PathBuf>,
    pub fail_on: FailOn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BomFormat {
    #[default]
    Csv,
    Html,
    Xlsx,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BomArgs {
    pub project: PathBuf,
    pub format: BomFormat,
    pub variant: Option<String>,
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfArgs {
    pub project: PathBuf,
    /// The page selection as typed; the export parses it.
    pub pages: Option<String>,
    pub variant: Option<String>,
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NetlistFormat {
    Listing,
    #[default]
    Net,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetlistArgs {
    pub project: PathBuf,
    pub format: NetlistFormat,
    pub variant: Option<String>,
    pub out: Option<PathBuf>,
}
