//! `signex-batch`: the headless batch exports for CI (#1304).
//!
//! `erc`, `bom`, `pdf` and `netlist` run on a project folder with no window.
//! The crate never links the GUI app (no iced, wgpu or preferences); the
//! bodies call the domain crates directly. It is not the #1923 command
//! runner: that is `signex-cli`, which drives the app.
//!
//! This library holds the argument model so tests reach the parser; the
//! binary in `main.rs` is the only place that touches the process.

mod args;
mod error;
mod exit;
mod parse;

pub use args::{
    BomArgs, BomFormat, Command, ErcArgs, ErcFormat, FailOn, NetlistArgs, NetlistFormat, PdfArgs,
};
pub use error::{USAGE, UsageError};
pub use exit::ExitStatus;
pub use parse::parse;
