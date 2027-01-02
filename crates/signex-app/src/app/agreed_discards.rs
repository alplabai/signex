//! Discard '<project>' of an Exit or Close Project prompt that asks again for
//! the rest. The answer is only noted here: the settings and their unsaved
//! mark stay until the project closes or Signex exits, so a Cancel at a later
//! prompt leaves them as they are, unsaved. See docs/DIRTY_STATE.md.
//! What an agreement covers is decided in `state/close_unsaved.rs`.

use std::path::PathBuf;

use iced::Task;

use super::state::AgreedDiscard;
use super::{Message, ProjectId, Signex};
use crate::extension::close_check::CloseTarget;

/// What the person agreed to discard in the Exit and Close Project under way.
#[derive(Debug, Default)]
pub(crate) struct AgreedDiscards {
    agreed: Vec<(CloseTarget, AgreedDiscard)>,
}

/// The person discards the unsaved changes of `paths` when `target` closes.
pub(crate) fn agree(app: &mut Signex, target: CloseTarget, paths: &[PathBuf]) {
    let docs = &app.document_state;
    let new = (paths.iter()).map(|path| (target, docs.agree_discard(path)));
    let agreed = &mut app.ui_state.agreed_discards.agreed;
    agreed.retain(|(of, old)| *of != target || !paths.contains(&old.path));
    agreed.extend(new);
}

/// What was agreed to go with `target`.
pub(crate) fn agreed_for(app: &Signex, target: CloseTarget) -> Vec<AgreedDiscard> {
    (app.ui_state.agreed_discards.agreed.iter())
        .filter(|(of, _)| *of == target)
        .map(|(_, agreed)| agreed.clone())
        .collect()
}

/// `unsaved` without the changes agreed to go with `target`: what is still
/// asked about.
pub(crate) fn still_asked(
    app: &Signex,
    target: CloseTarget,
    unsaved: Vec<PathBuf>,
) -> Vec<PathBuf> {
    (app.document_state).still_asked(unsaved, &agreed_for(app, target))
}

/// A new close of `target` starts: earlier answers no longer hold.
pub(crate) fn forget(app: &mut Signex, target: CloseTarget) {
    let agreed = &mut app.ui_state.agreed_discards.agreed;
    agreed.retain(|(of, _)| *of != target);
}

/// The project `id` closes now and nothing can hold it any more: drop what
/// was agreed to go with it.
pub(crate) fn discard_with_project(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let target = CloseTarget::Project(id);
    let gone = (app.document_state).agreed_to_go(&agreed_for(app, target));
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
