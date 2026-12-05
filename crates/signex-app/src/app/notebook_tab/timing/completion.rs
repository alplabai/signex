//! The `#wav…` completion (#3522, mockup row 230 E5): `#` and two or more
//! letters of `wavedrom` typed in the editor open a popup under the line
//! with a timing and a register skeleton (`signex_notebook::
//! block_completions`). Up and Down move its highlight, Enter or a press on
//! a row writes the block over what was typed, Esc closes it. Nothing is
//! completed inside a block's WaveJSON (Q-N5).

use std::sync::Arc;

use iced::advanced::text::Position;
use iced::widget::text_editor::{Action, Cursor, Edit};
use signex_notebook::{BlockCompletion, NotebookDocument, block_completions};

use crate::app::notebook_tab::NotebookText;

/// An open completion.
#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    /// What was typed after the `#`.
    pub typed: String,
    /// The 0-based body line of the `#` and its byte index in the line.
    pub line: usize,
    pub start: usize,
    pub rows: Vec<BlockCompletion>,
    /// The highlighted row.
    pub row: usize,
}

impl Completion {
    /// Move the highlight one row, staying on the list.
    pub fn step(&mut self, down: bool) {
        let last = self.rows.len().saturating_sub(1);
        self.row = if down {
            (self.row + 1).min(last)
        } else {
            self.row.saturating_sub(1)
        };
    }

    /// Row `row`, or the highlighted one.
    pub fn chosen(&self, row: Option<usize>) -> Option<&BlockCompletion> {
        self.rows.get(row.unwrap_or(self.row))
    }
}

/// The completion for the word before `text`'s cursor, when it is `#` and
/// a prefix of a block function; `None` otherwise. A block is labelled by
/// the line of `doc`'s file it is written on.
pub(crate) fn completion_at(doc: &NotebookDocument, text: &NotebookText) -> Option<Completion> {
    let (line, index) = text.cursor();
    let typed_line = text.content.line(line)?;
    let before = typed_line.text.get(..index)?;
    let start = before.rfind('#')?;
    let typed = &before[start + 1..];
    if !typed.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let rows = block_completions(typed, doc.file_line(line), &text.outline);
    if rows.is_empty() {
        return None;
    }
    Some(Completion {
        typed: typed.to_string(),
        line,
        start,
        rows,
        row: 0,
    })
}

/// Write `chosen` over the `#` and what was typed after it, as one edit of
/// the editor (Undo takes it back).
pub(crate) fn accept(text: &mut NotebookText, completion: &Completion, chosen: &BlockCompletion) {
    let (line, index) = text.cursor();
    if line != completion.line || index < completion.start {
        return;
    }
    text.content.move_to(Cursor {
        position: Position { line, index },
        selection: Some(Position {
            line,
            index: completion.start,
        }),
    });
    text.content
        .perform(Action::Edit(Edit::Paste(Arc::new(chosen.text.clone()))));
}
