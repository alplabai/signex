//! The STEP model of the footprint being edited (#3132). Tools ▸ Attach STEP
//! Model… and Attach STEP… in the Properties panel's 3D model section
//! (`panels/footprint_editor_properties/body/model_section.rs`) send
//! [`StepModelMsg::AttachRequested`]; the tab's host
//! (`app/dispatch/library/step_model.rs`) picks and reads the file off the UI
//! thread, refuses a file that is not STEP or is over the model limit, and
//! [`attach_to_editor`] embeds the rest in the file's `[[models]]` section
//! (#3107), keyed by its SHA-256, as one undo step. Nothing is written under
//! `step/`. Flow and messages: docs/USER_GUIDE.md, "The footprint's STEP model".

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_library::{FootprintFile, StepAttachment, StepFileRefusal};
use uuid::Uuid;

use crate::app::FootprintDocument;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

/// The STEP model flow of one footprint tab.
#[derive(Debug, Clone)]
pub enum StepModelMsg {
    /// Attach STEP… or the Tools row was pressed: open the file dialog.
    AttachRequested,
    /// The dialog answered for `footprint`, the one being edited when it
    /// opened; `None` when it was cancelled.
    FilePicked {
        footprint: Uuid,
        file: Option<PathBuf>,
    },
    /// The picked `file` was read off the UI thread, or refused.
    FileRead {
        footprint: Uuid,
        file: PathBuf,
        read: Result<StepModelBytes, StepFileRefusal>,
    },
    /// Remove was pressed: drop the attachment of the footprint being edited.
    RemoveRequested,
}

/// A picked STEP file's bytes, shared so the message stays cheap to clone.
#[derive(Clone)]
pub struct StepModelBytes(pub Arc<[u8]>);

impl std::fmt::Debug for StepModelBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "StepModelBytes({} bytes)", self.0.len())
    }
}

/// The message `msg` sends to the footprint tab at `path`.
pub(crate) fn step_model_msg(path: &Path, msg: StepModelMsg) -> LibraryMessage {
    LibraryMessage::PrimitiveEditorEvent {
        path: path.to_path_buf(),
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::StepModel(msg)),
    }
}

/// Embed a freshly picked STEP file in `file` and attach it to the
/// footprint `footprint`, at no offset or turn. `None`, with nothing
/// embedded, when the file holds no such footprint. Pure: the caller saves
/// the file as for any other edit.
pub fn attach_step(
    file: &mut FootprintFile,
    footprint: Uuid,
    bytes: &[u8],
    filename: &str,
) -> Option<StepAttachment> {
    file.attach_step_model(footprint, filename, bytes)
}

/// [`attach_step`] on the tab's file as one undo step; the tab is dirty and
/// a Save writes the model. `None`, with no step, when the footprint is no
/// longer in the file.
pub(crate) fn attach_to_editor(
    editor: &mut FootprintDocument,
    footprint: Uuid,
    bytes: &[u8],
    filename: &str,
) -> Option<StepAttachment> {
    if !editor
        .draft
        .file
        .footprints
        .iter()
        .any(|f| f.uuid == footprint)
    {
        return None;
    }
    editor.push_history();
    let attached = attach_step(&mut editor.draft.file, footprint, bytes, filename);
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
    attached
}

/// Drop the attachment of the footprint being edited as one undo step;
/// `false`, with no step, when it has none. The model leaves the file on the
/// next Save unless another footprint of the file attaches it.
pub(crate) fn remove_from_editor(editor: &mut FootprintDocument) -> bool {
    if editor.primitive().step_attachment.is_none() {
        return false;
    }
    editor.push_history();
    editor.primitive_mut().step_attachment = None;
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
    true
}

#[cfg(test)]
#[path = "step_attach_tests.rs"]
mod tests;
