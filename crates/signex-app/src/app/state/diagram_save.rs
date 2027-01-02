//! The save of a block diagram (ADR-0006) as one core operation of
//! [`DocumentState`], as `sheet_save.rs` is for a sheet. The app side is
//! `block_diagram/io.rs`.

use std::ops::ControlFlow;
use std::path::Path;

use signex_types::block_diagram::{BlockDiagram, encode_block_diagram};

use super::DocumentState;
use super::save_plan::{AdmittedSave, SaveExpect};
use super::save_step::{FileSaveAnswers, FileSaveRequest, SaveStep};
use super::sheet_refs::file_label;
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::app::core::block_diagram_refusal::Refusal;
use crate::persist::ContentHash;

/// The write of a block diagram.
pub(crate) struct DiagramSaveWrite {
    pub(crate) save: AdmittedSave,
    /// The diagram as it is written: what the file holds once it landed.
    pub(crate) diagram: BlockDiagram,
    pub(crate) bytes: Vec<u8>,
    pub(crate) hash: ContentHash,
    pub(crate) expect: SaveExpect,
    /// Never saved before: a file found at its path is another one.
    pub(crate) is_new: bool,
}

/// How the write of a block diagram ended.
pub(crate) enum DiagramSaveEnd {
    /// The file holds `diagram`, and its bytes have `hash`.
    Written {
        diagram: BlockDiagram,
        hash: ContentHash,
    },
    /// A newer save of the file landed first; this one wrote nothing.
    Superseded,
    /// Nothing was written. Why, as it is told.
    Failed(String),
}

impl DocumentState {
    /// The next step of the diagram save `request`. In this order: what
    /// refuses a start; whether the diagram is open, writable and at rest;
    /// the encoding; the store. A save that is written is noted, and another
    /// one is refused until it lands. One that waits is not: it is asked
    /// again.
    pub(crate) fn plan_diagram_save(
        &mut self,
        request: FileSaveRequest,
        answers: FileSaveAnswers<'_>,
    ) -> Result<SaveStep<DiagramSaveWrite>, Refusal> {
        let started = self.may_file_save_start(&request, answers.moved_away.as_ref());
        let FileSaveRequest {
            path,
            check,
            asked_by,
            queued_before: _,
        } = request;
        started.map_err(|why| unwritable(&path, why.save_line(&path)))?;
        let editor = self.savable_diagram(&path)?;
        let is_new = editor.is_new();
        let (diagram, bytes) = encoded_diagram(editor, &path)?;
        let expect = self.save_expectation(check, &path, false);
        let stored = (self.save_to_store(&path, None, asked_by, answers.store))
            .map_err(|error| Refusal::of_save(&error))?;
        let save = match stored {
            ControlFlow::Continue(save) => save,
            ControlFlow::Break(step) => return Ok(step),
        };
        self.block_diagrams.saving.insert(path);
        Ok(SaveStep::Write(Box::new(DiagramSaveWrite {
            save,
            diagram,
            hash: ContentHash::of(&bytes),
            bytes,
            expect,
            is_new,
        })))
    }

    /// The write of the diagram at `path` ended. Only what was written
    /// counts as saved: an edit made meanwhile keeps the document unsaved.
    pub(crate) fn land_diagram_save(&mut self, path: &Path, end: DiagramSaveEnd) {
        self.block_diagrams.saving.remove(path);
        self.document_saves.finish(path);
        match end {
            DiagramSaveEnd::Written { diagram, hash } => {
                if let Some(editor) = self.block_diagrams.editors.get_mut(path) {
                    editor.note_saved(diagram);
                }
                self.document_saves.set_baseline(path.to_path_buf(), hash);
                self.document_saves.clear_failure(path);
                self.sync_block_diagram_dirty_flag(path);
            }
            DiagramSaveEnd::Superseded => {}
            DiagramSaveEnd::Failed(reason) => {
                (self.document_saves).record_failure(path.to_path_buf(), reason);
            }
        }
    }
}

/// The diagram a save writes, and its file's bytes.
fn encoded_diagram(
    editor: &BlockDiagramEditor,
    path: &Path,
) -> Result<(BlockDiagram, Vec<u8>), Refusal> {
    let diagram = editor.diagram.clone();
    let text =
        encode_block_diagram(&diagram).map_err(|error| unwritable(path, error.to_string()))?;
    Ok((diagram, text.into_bytes()))
}

fn unwritable(path: &Path, reason: String) -> Refusal {
    let file = file_label(path);
    Refusal::Unwritable { file, reason }
}

#[cfg(test)]
#[path = "diagram_save_tests.rs"]
mod tests;
