//! `signex-batch`: the headless batch exports for CI (#1304).
//!
//! `erc`, `bom`, `pdf` and `netlist` run on a project folder with no window,
//! and `outjob` runs an Export Job's schematic outputs (#3636).
//! The crate never links the GUI app (no iced, wgpu or preferences); the
//! bodies call the domain crates directly. It is not the #1923 command
//! runner: that is `signex-cli`, which drives the app.
//!
//! This library holds the argument model and the subcommand bodies, and no
//! file IO: files come through the [`ProjectFiles`] port, and [`run`] hands
//! back an [`Outcome`] instead of printing. The binary in `main.rs` is the
//! only place that touches the process and the only one that names the
//! file-system adapter (ADR-0006).

mod args;
// Read by the Export Job's board outputs once they are wired in.
#[allow(dead_code)]
mod board;
mod bom;
mod clock;
mod erc;
mod erc_report;
mod error;
mod exit;
mod files;
mod frames;
mod images;
mod library_columns;
mod netlist;
mod out_guard;
mod outcome;
mod outjob;
mod parse;
mod pdf;
mod project;
mod scope;
mod variant;

#[cfg(test)]
mod testing;

pub use args::{
    BomArgs, BomFormat, Command, ErcArgs, ErcFormat, FailOn, NetlistArgs, NetlistFormat,
    OutjobArgs, OutjobFormat, PdfArgs,
};
pub use error::{USAGE, UsageError};
pub use exit::ExitStatus;
pub use files::{FileError, LibrarySource, MAX_FILE_BYTES, ProjectFiles};
pub use library_columns::{LibraryColumns, library_columns};
pub use outcome::{Outcome, run};
pub use parse::{parse, parse_os};
