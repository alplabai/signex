//! Notes placed on the design (#2679): a sheet's text notes and a board's
//! strings on its Notes layer. The Annotations panel lists them beside the
//! notebook's blocks and goes to each on its sheet or board
//! (`docs/NOTEBOOK_ANNOTATIONS.md`, "Notes on sheets and boards").

use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use signex_types::schematic::{Point, SchematicSheet};
use uuid::Uuid;

use crate::filter::Filter;
use crate::scan::{SNIPPET_MAX_CHARS, TITLE_MAX_CHARS, clip_chars};

/// Where a placed note is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesignNoteKind {
    /// A text note on a schematic sheet.
    Sheet,
    /// A board string on the Notes layer.
    Board,
}

/// One note placed on a sheet or a board.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignNote {
    pub kind: DesignNoteKind,
    /// The note's own id on its sheet or board.
    pub object: Uuid,
    /// The first line that is not blank, cut at [`TITLE_MAX_CHARS`].
    pub title: String,
    /// The lines after it on one line, cut at [`SNIPPET_MAX_CHARS`].
    pub snippet: String,
    /// The whole text, for the text filter.
    pub text: String,
    /// Where it is placed, mm.
    pub at: Point,
}

impl DesignNote {
    fn new(kind: DesignNoteKind, object: Uuid, text: &str, at: Point) -> Self {
        let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        let title = lines.next().unwrap_or_default();
        let rest = lines.collect::<Vec<_>>().join(" ");
        Self {
            kind,
            object,
            title: clip_chars(title, TITLE_MAX_CHARS, true),
            snippet: clip_chars(&rest, SNIPPET_MAX_CHARS, true),
            text: text.to_string(),
            at,
        }
    }
}

/// The text notes of `sheet`, in the order the sheet keeps them.
pub fn sheet_notes(sheet: &SchematicSheet) -> Vec<DesignNote> {
    sheet
        .text_notes
        .iter()
        .map(|note| DesignNote::new(DesignNoteKind::Sheet, note.uuid, &note.text, note.position))
        .collect()
}

/// The strings on the Notes layer of `board`, in the order the board keeps
/// them. A string on any other layer (silkscreen, copper, fabrication) is
/// part of the product, not a note about it.
pub fn board_notes(board: &PcbBoard) -> Vec<DesignNote> {
    let notes = Some(PcbLayer::Technical(TechnicalLayer::Notes));
    board
        .texts
        .iter()
        .filter(|text| text.pcb_layer() == notes)
        .map(|text| DesignNote::new(DesignNoteKind::Board, text.uuid, &text.text, text.position))
        .collect()
}

impl Filter {
    /// Whether a list under these filters shows `note`. A placed note names
    /// no part, has no status and is undated, so a part, status or date
    /// filter leaves it out (an undated block passes only
    /// [`DateWindow::Any`](crate::DateWindow::Any) too); the text filter
    /// reads its whole text. The kind chips are the notebook's kinds and do
    /// not apply.
    pub fn shows_design_note(&self, note: &DesignNote) -> bool {
        if self.part.is_some() || self.status.is_some() || self.date.days().is_some() {
            return false;
        }
        let needle = self.query.trim().to_lowercase();
        needle.is_empty() || note.text.to_lowercase().contains(&needle)
    }
}
