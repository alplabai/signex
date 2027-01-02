//! What a sheet command answers, known before its run or read after it.

use std::fmt;

use serde_json::Value;
use signex_engine::EngineNotice;
use signex_types::schematic::{SchematicSheet, SelectedItem};

/// What a sheet command answers.
#[derive(Debug)]
pub(crate) enum SheetAnswer {
    /// Only that it ran.
    Ran,
    /// Known before the run, which fills in `changed` where the answer has it.
    Planned(Value),
    /// Read from the sheet as the run left it.
    Read(ReadSheet),
    /// The object the edit is about, as the run left it. When the sheet no
    /// longer has it the command is refused, and a request's own step is taken
    /// back.
    Object(ReadObject),
}

/// Reads an answer from the sheet after the run, what the engine said of the
/// run, and whether the sheet changed.
pub(crate) struct ReadSheet(pub(crate) Box<ReadAnswer>);

type ReadAnswer = dyn FnOnce(&SchematicSheet, &[EngineNotice], bool) -> Value;

/// An object to answer, and what its answer has besides its id, kind and
/// geometry.
pub(crate) struct ReadObject {
    pub(crate) item: SelectedItem,
    pub(crate) adds: Box<AddToAnswer>,
}

/// Adds to the object's answer from the sheet after the run and what the
/// engine said of the run.
type AddToAnswer = dyn FnOnce(&SchematicSheet, &[EngineNotice], &WordNotice, &mut Value);

/// The Messages line of an engine notice. The shell words it.
pub(crate) type WordNotice = dyn Fn(&EngineNotice) -> String;

impl fmt::Debug for ReadSheet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReadSheet")
    }
}

impl fmt::Debug for ReadObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ReadObject({})", self.item.uuid)
    }
}
