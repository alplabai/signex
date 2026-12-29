//! `ForeignConverter`: one run of a converter process
//! (docs/LIBRARY_CONVERTER_CONTRACT.md). What its lines mean, the staging
//! folder and the move into place are not the port's.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;
use std::time::Duration;

use signex_io::{EffectScope, Reply, StoreKey};

/// Runs converters.
pub trait ForeignConverter: Send + Sync {
    /// Run one converter to its end. However the run ends, no process it
    /// started is left when `reply` is answered.
    fn convert(
        &self,
        scope: &EffectScope,
        run: ConverterRun,
        reply: Reply<Result<ConversionEnd, ConverterFailure>>,
    );
}

/// One converter run that may write under `output`.
#[derive(Debug)]
pub struct ConverterRun {
    pub output: StoreKey,
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// The folder it runs in.
    pub folder: PathBuf,
    /// Stop it after this long without a line on its standard output.
    pub silence: Duration,
    /// Its standard output is read no further than this many bytes.
    pub stdout_cap: usize,
    /// Set by the caller to stop it.
    pub cancel: Arc<AtomicBool>,
    /// Gets each line of its standard output, before the answer.
    pub lines: Sender<ConverterLine>,
}

/// One line of a converter's standard output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConverterLine {
    Text(String),
    /// A line too long to keep; how many bytes it had.
    Oversized(usize),
}

/// The converter ended by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionEnd {
    /// `None` when a signal ended it.
    pub code: Option<i32>,
    /// How it ended, in the system's words.
    pub status: String,
    /// The end of what it wrote to its standard error.
    pub stderr_tail: String,
    /// A process it left behind still held its standard output, and was
    /// stopped.
    pub output_held: bool,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConverterFailure {
    /// The scope does not reach the output folder; nothing was started.
    OutsideScope,
    NotStarted(String),
    /// The caller cancelled it; it was stopped.
    Cancelled,
    /// It wrote no line for the whole silence limit; it was stopped.
    Silent,
    /// Its end could not be waited for; it was stopped.
    Lost(String),
}
