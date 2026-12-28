//! The Re-sync review (mockup row 210): the side sheet a Re-sync opens when
//! a block would become unlinked. Ticking and unticking is view state;
//! Apply selected unlinks the checked blocks as one undo step
//! (`signex_types::block_diagram::unlink_blocks`) and says so in Messages
//! and in a toast with Undo (#3051). An unchecked row is not remembered:
//! the next Re-sync lists it again, checked. Cancel leaves the diagram as it
//! is.

use std::path::Path;

use iced::Task;
use signex_i18n::{Translatable, ids, t};
use signex_types::block_diagram::unlink_blocks;
use uuid::Uuid;

use crate::app::toast::ToastUndo;
use crate::app::{Message, Signex};
use crate::extension::EditKind;

/// What happened in the review side sheet.
#[derive(Debug, Clone, PartialEq)]
pub enum ReviewEvent {
    /// A row ticked (`true`) or unticked.
    RowToggled(Uuid, bool),
    /// The Unlinked group's box: every row on or off.
    AllToggled(bool),
    /// The pointer entered a row (its block) or left it (`None`): the
    /// block is outlined on the diagram while it is over the row.
    RowHovered(Option<Uuid>),
    /// Cancel, the close button or Close.
    Closed,
    ApplyPressed,
}

impl Signex {
    pub(super) fn block_diagram_review_event(
        &mut self,
        path: &Path,
        event: ReviewEvent,
    ) -> Task<Message> {
        block_diagram_review_event(self, path, event)
    }

    /// Unlink the checked blocks as one undo step and close the review; a
    /// toast with Undo says so (#3051). A diagram a lease hook holds keeps
    /// what it has and the review stays open (#3174); the line is in
    /// Messages.
    fn apply_review(&mut self, path: &Path) -> Task<Message> {
        let depth = self.document_state.settings.undo_depth;
        let Some(editor) = self.document_state.block_diagrams.editors.get(path) else {
            return Task::none();
        };
        let tab = super::view_of(&mut self.document_view.block_diagrams, path);
        let Some(review) = tab.review.take() else {
            return Task::none();
        };
        if editor.is_read_only() {
            return Task::none();
        }
        let checked = review.checked();
        let applied = unlink_blocks(&editor.diagram, &checked);
        let changed = applied.diagram != editor.diagram;
        if changed && self.refuse_if_leased(path, EditKind::Edit).is_some() {
            super::view_of(&mut self.document_view.block_diagrams, path).review = Some(review);
            return Task::none();
        }
        let Some(editor) = self.document_state.block_diagrams.editors.get_mut(path) else {
            return Task::none();
        };
        let tab = super::view_of(&mut self.document_view.block_diagrams, path);
        let step = if changed {
            tab.camera.hold(&editor.diagram);
            let before = std::mem::replace(&mut editor.diagram, applied.diagram);
            editor.record(before, depth);
            tab.prune(&editor.diagram);
            Some(ToastUndo::BlockDiagram {
                path: path.to_path_buf(),
                steps: editor.undo.len(),
                after: Box::new(editor.diagram.clone()),
            })
        } else {
            None
        };
        self.document_state.sync_block_diagram_dirty(path);
        if checked.is_empty() {
            return Task::none();
        }
        let line = t!(
            self.ui_state.i18n,
            ids::BLOCK_DIAGRAM_REVIEW_APPLIED,
            "blocks" => checked.len(),
            "file" => super::file_name(path)
        );
        crate::diagnostics::log_info(line.into_string());
        let Some(step) = step else {
            return Task::none();
        };
        let said =
            Translatable::new(ids::BLOCK_DIAGRAM_REVIEW_APPLIED_TOAST).arg("blocks", checked.len());
        self.show_undo_toast(said, step)
    }
}

fn block_diagram_review_event(app: &mut Signex, path: &Path, event: ReviewEvent) -> Task<Message> {
    if event == ReviewEvent::ApplyPressed {
        // Apply finishes the Re-sync: the status is checked again
        // (#3179), or it would still count the unlinks just made.
        let toast = app.apply_review(path);
        return Task::batch([toast, app.check_block_diagram_sync(path)]);
    }
    let Some(tab) = app.open_diagram_view_mut(path) else {
        return Task::none();
    };
    let Some(review) = tab.review.as_mut() else {
        return Task::none();
    };
    match event {
        ReviewEvent::RowToggled(block, on) => {
            if let Some(row) = review.unlink.iter_mut().find(|row| row.block == block) {
                row.checked = on;
            }
        }
        ReviewEvent::AllToggled(on) => {
            review.unlink.iter_mut().for_each(|row| row.checked = on);
        }
        ReviewEvent::RowHovered(block) => review.hovered = block,
        ReviewEvent::Closed | ReviewEvent::ApplyPressed => tab.review = None,
    }
    Task::none()
}
