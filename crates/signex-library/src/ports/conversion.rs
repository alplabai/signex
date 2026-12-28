//! `ForeignConverter`: one run of a converter process
//! (docs/LIBRARY_CONVERTER_CONTRACT.md). What its lines mean, the staging
//! folder and the move into place are not the port's.
//!
//! The process code is still the app's. The native adapter over it, and the
//! contract suite run on that adapter, come with library unit L7; until then
//! a host installs none and a run answers `Unsupported`.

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
    /// Set by the caller to stop it.
    pub cancel: Arc<AtomicBool>,
    /// Gets each line of its standard output, before the answer.
    pub lines: Sender<String>,
}

/// The converter ended by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionEnd {
    /// `None` when a signal ended it.
    pub code: Option<i32>,
    /// The end of what it wrote to its standard error.
    pub stderr_tail: String,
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
