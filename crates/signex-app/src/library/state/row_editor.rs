//! One open Component row as a borrowed pair of its halves (ADR-0006 H7,
//! epic #2326 slice 4a): the draft (`RowDraft`, core-bound) and its view
//! (`RowEditorView`, GUI). The update and view functions of the Component
//! Preview take the pair, so they no longer need the two halves stored
//! together in one `ComponentPreviewState`.

use super::{ComponentPreviewState, RowDraft, RowEditorView};

/// Both halves of an open row, for reading.
#[derive(Debug, Clone, Copy)]
pub struct RowEditor<'a> {
    pub draft: &'a RowDraft,
    pub gui: &'a RowEditorView,
}

/// Both halves of an open row, for editing.
#[derive(Debug)]
pub struct RowEditorMut<'a> {
    pub draft: &'a mut RowDraft,
    pub gui: &'a mut RowEditorView,
}

impl ComponentPreviewState {
    /// This row's halves, for reading.
    pub fn editor(&self) -> RowEditor<'_> {
        RowEditor {
            draft: &self.draft,
            gui: &self.gui,
        }
    }

    /// This row's halves, for editing.
    pub fn editor_mut(&mut self) -> RowEditorMut<'_> {
        RowEditorMut {
            draft: &mut self.draft,
            gui: &mut self.gui,
        }
    }
}

impl<'a> RowEditor<'a> {
    /// The prefix the picker beside a measurement's number shows: the one
    /// picked, else the one the stored value displays with, else none.
    pub fn measurement_prefix(&self, name: &str) -> signex_types::quantity::SiPrefix {
        self.gui
            .params_prefix
            .get(name)
            .copied()
            .or_else(|| {
                self.draft
                    .row
                    .parameters
                    .get(name)
                    .and_then(|v| v.measurement_parts())
                    .map(|p| p.prefix)
            })
            .unwrap_or(signex_types::quantity::SiPrefix::One)
    }

    /// The first parameter (by name) whose pending edit does not parse, with
    /// why. Save stays disabled while there is one.
    pub fn first_unparsed_field(self) -> Option<(&'a str, &'a str)> {
        self.gui
            .params_error
            .iter()
            .min_by(|a, b| a.0.cmp(b.0))
            .map(|(name, why)| (name.as_str(), why.as_str()))
    }

    /// Unsaved work: the dirty flag, or a half-typed numeric value still in
    /// an edit buffer (those do not set `dirty` until they parse).
    pub fn has_unsaved_edits(&self) -> bool {
        self.draft.dirty || !self.gui.params_edit_buf.is_empty()
    }
}

impl RowEditorMut<'_> {
    /// Both halves, for reading.
    pub fn as_editor(&self) -> RowEditor<'_> {
        RowEditor {
            draft: self.draft,
            gui: self.gui,
        }
    }
}
