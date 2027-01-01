//! Discard '<project>' of an Exit or Close Project prompt that asks again for
//! the rest. The answer is only noted here: the settings and their unsaved
//! mark stay until the project closes or Signex exits, so a Cancel at a later
//! prompt leaves them as they are, unsaved. See docs/DIRTY_STATE.md.

use std::path::{Path, PathBuf};

use iced::Task;

use super::{Message, ProjectId, Signex};
use crate::extension::close_check::CloseTarget;

/// What the person agreed to discard in the Exit and Close Project under way.
#[derive(Debug, Default)]
pub(crate) struct AgreedDiscards {
    agreed: Vec<AgreedDiscard>,
}

/// One file's unsaved changes, as they were when the discard was agreed.
#[derive(Debug)]
struct AgreedDiscard {
    target: CloseTarget,
    path: PathBuf,
    /// The document's revision then: a later change is asked about again.
    revision: Option<u64>,
}

/// The person discards the unsaved changes of `paths` when `target` closes.
pub(crate) fn agree(app: &mut Signex, target: CloseTarget, paths: &[PathBuf]) {
    let docs = &app.document_state;
    let new = paths.iter().map(|path| AgreedDiscard {
        target,
        path: path.clone(),
        revision: docs.document_revision(path),
    });
    let agreed = &mut app.ui_state.agreed_discards.agreed;
    agreed.retain(|old| old.target != target || !paths.contains(&old.path));
    agreed.extend(new);
}

/// `unsaved` without the changes agreed to go with `target`: what is still
/// asked about.
pub(crate) fn still_asked(
    app: &Signex,
    target: CloseTarget,
    mut unsaved: Vec<PathBuf>,
) -> Vec<PathBuf> {
    unsaved.retain(|path| !is_agreed(app, target, path));
    unsaved
}

/// Whether the changes `path` holds now were agreed to go with `target`.
fn is_agreed(app: &Signex, target: CloseTarget, path: &Path) -> bool {
    let revision = app.document_state.document_revision(path);
    (app.ui_state.agreed_discards.agreed.iter())
        .any(|old| old.target == target && old.path == path && old.revision == revision)
}

/// A new close of `target` starts: earlier answers no longer hold.
pub(crate) fn forget(app: &mut Signex, target: CloseTarget) {
    let agreed = &mut app.ui_state.agreed_discards.agreed;
    agreed.retain(|old| old.target != target);
}

/// The project `id` closes now and nothing can hold it any more: drop what
/// was agreed to go with it.
pub(crate) fn discard_with_project(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let target = CloseTarget::Project(id);
    let docs = &app.document_state;
    let gone: Vec<PathBuf> = (app.ui_state.agreed_discards.agreed.iter())
        .filter(|old| old.target == target && docs.is_document_dirty(&old.path))
        .map(|old| old.path.clone())
        .collect();
    forget(app, target);
    let mut tasks = Vec::with_capacity(gone.len());
    for path in &gone {
        let file = super::state::sheet_refs::file_label(path);
        crate::diagnostics::log_info(format!(
            "Close Project: the unsaved settings of {file} were discarded"
        ));
        tasks.push(app.discard_document_draft(path));
    }
    Task::batch(tasks)
}
