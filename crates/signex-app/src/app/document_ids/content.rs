//! The data of a document held in memory, borrowed read-only: what
//! `read_document` serialises and what an extension view reads (#3891).
//! One lookup for both, so the two never read different data.

use serde_json::Value;
use signex_library::{FootprintFile, SymbolFile};
use signex_types::pcb::PcbBoard;
use signex_types::project::ProjectData;
use signex_types::schematic::SchematicSheet;

use crate::app::Signex;
use crate::app::document::DocumentKey;

/// A loaded document's data, borrowed. It holds shared borrows only, so
/// nothing reached through it can change the document.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum DocumentContent<'a> {
    /// A schematic sheet.
    Sheet(&'a SchematicSheet),
    /// A board.
    Board(&'a PcbBoard),
    /// A symbol file, as its editor holds it now.
    Symbol(&'a SymbolFile),
    /// A footprint file, as its editor holds it now.
    Footprint(&'a FootprintFile),
    /// A project's `.snxprj` data.
    Project(&'a ProjectData),
}

impl DocumentContent<'_> {
    /// The data as JSON, in the serialisation the domain types carry: the
    /// value `read_document` pages through, but for a board, which it
    /// answers in the edit frame (`pcb_edit_frame`).
    pub fn to_json(self) -> Result<Value, serde_json::Error> {
        match self {
            Self::Sheet(sheet) => serde_json::to_value(sheet),
            Self::Board(board) => serde_json::to_value(board),
            Self::Symbol(file) => serde_json::to_value(file),
            Self::Footprint(file) => serde_json::to_value(file),
            Self::Project(data) => serde_json::to_value(data),
        }
    }
}

impl Signex {
    /// The data of the document held under `key`, or why there is none to
    /// read. Reads memory only: no file, no UI state.
    pub(crate) fn held_document_content(
        &self,
        key: &DocumentKey,
    ) -> Result<DocumentContent<'_>, String> {
        let docs = &self.document_state;
        match key {
            DocumentKey::Schematic(path) => docs
                .engines
                .get(path)
                .map(|engine| DocumentContent::Sheet(engine.document()))
                .ok_or_else(|| "the sheet is not loaded".into()),
            DocumentKey::Pcb(path) => docs
                .pcb_board(path)
                .map(DocumentContent::Board)
                .ok_or_else(|| "the board is not loaded".into()),
            DocumentKey::Symbol(path) => docs
                .symbol_editors
                .get(path)
                .map(|editor| DocumentContent::Symbol(&editor.draft.file))
                .ok_or_else(|| "the symbol file is not loaded".into()),
            DocumentKey::Footprint(path) => docs
                .footprint_editors
                .get(path)
                .map(|editor| DocumentContent::Footprint(&editor.draft.file))
                .ok_or_else(|| "the footprint file is not loaded".into()),
            DocumentKey::Project(id) => docs
                .project_by_id(*id)
                .map(|project| DocumentContent::Project(&project.data))
                .ok_or_else(|| "the project is not loaded".into()),
            DocumentKey::Row(_) => Err("a component row has no document data to read yet".into()),
            DocumentKey::BlockDiagram(_) => {
                Err("a block diagram is read with `query_block_diagram`".into())
            }
        }
    }
}
