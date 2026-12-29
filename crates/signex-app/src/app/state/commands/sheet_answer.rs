//! What a sheet command answers, known before its run or read after it.

use std::fmt;

use serde_json::Value;
use signex_engine::EngineNotice;
use signex_types::schematic::SchematicSheet;

/// What a sheet command answers.
#[derive(Debug)]
pub(crate) enum SheetAnswer {
    /// Only that it ran.
    Ran,
    /// Known before the run, which fills in `changed` where the answer has it.
    Planned(Value),
    /// Read from the sheet as the run left it.
    Read(ReadSheet),
}

/// Reads an answer from the sheet after the run, what the engine said of the
/// run, and whether the sheet changed.
pub(crate) struct ReadSheet(pub(crate) Box<ReadAnswer>);

type ReadAnswer = dyn FnOnce(&SchematicSheet, &[EngineNotice], bool) -> Value;

impl fmt::Debug for ReadSheet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReadSheet")
    }
}
