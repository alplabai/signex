//! The steps of a document: its own Undo and Redo, and the taking back of a
//! command client's step (`revert`). Each is a side of a kind that has it.

use std::path::Path;
use std::sync::Arc;

use signex_engine::{StepMark, StepProvenance, UndoGroupId};

use super::{document_kind_at, document_kinds};
use crate::app::Signex;
use crate::app::command::{Ran, TakenBack, refused};
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentKind;
use crate::app::state::DocumentState;

/// The Undo and Redo of a kind whose documents have a [`DocumentKey`]. Each
/// method answers `None` for a key of another kind, so one kind answers.
pub(crate) trait StepHistory: Sync {
    /// `(can_undo, can_redo)`: what the window's Undo and Redo show.
    fn availability(&self, app: &Signex, key: &DocumentKey) -> Option<(bool, bool)>;

    /// Step back (`undo`) or forward from the document's window. Whether
    /// the history moved.
    fn step(&self, app: &mut Signex, key: &DocumentKey, undo: bool) -> Option<bool>;

    /// `undo document=..` or `redo document=..` on the document called
    /// `name`.
    fn step_by_command(
        &self,
        app: &mut Signex,
        key: &DocumentKey,
        name: &str,
        undo: bool,
    ) -> Option<Ran>;

    /// Give `provenance` to the steps recorded after `mark` in every history
    /// of this kind, of parked documents too (#3067).
    fn stamp_steps_after(
        &self,
        docs: &mut DocumentState,
        mark: StepMark,
        provenance: &Arc<StepProvenance>,
    );

    /// Close every open typing run of this kind, so the next edit is a step
    /// of its own.
    fn end_typing_runs(&self, docs: &mut DocumentState);

    /// Does the document hold a step the person undid and can redo, whether
    /// or not its window offers it now ([`Self::availability`])? A new step
    /// would drop it. `false` for a key of another kind.
    fn has_undone_step(&self, app: &Signex, key: &DocumentKey) -> bool;
}

/// `revert` on a kind that takes a command client's step back.
pub(crate) trait AgentSteps: Sync {
    /// Why `group` cannot be taken back at `path` now; `None` when it can.
    fn refusal(&self, app: &Signex, path: &Path, group: UndoGroupId) -> Option<String>;

    /// Is `group` held at `path` under a later step?
    fn is_older(&self, app: &Signex, path: &Path, group: UndoGroupId) -> bool;

    /// Can an older step, chosen edits or several steps go back as one new
    /// step? If not, only the newest step goes back.
    fn takes_back_as_new_step(&self) -> bool;

    /// What a refusal calls a document of this kind.
    fn noun(&self) -> &'static str;

    /// Take back every step of `group` on top of the document at `path`:
    /// what went back, and why it stopped, if it did.
    fn take_back(
        &self,
        app: &mut Signex,
        path: &Path,
        group: UndoGroupId,
    ) -> (Option<TakenBack>, Option<String>);
}

/// The answer of `undo` (else `redo`) on a history that did not move.
pub(super) fn nothing_to_step(undo: bool) -> Ran {
    refused(if undo {
        "Nothing to undo"
    } else {
        "Nothing to redo"
    })
}

/// [`nothing_to_step`] when a history with `(can_undo, can_redo)` has no
/// step that way; `None` when it has one.
pub(super) fn refuse_no_step((can_undo, can_redo): (bool, bool), undo: bool) -> Option<Ran> {
    let can = if undo { can_undo } else { can_redo };
    (!can).then(|| nothing_to_step(undo))
}

/// The answer of `undo` and `redo` on the document `key`, called `name`, of
/// a kind only its window steps.
pub(crate) fn not_stepped_by_command(key: &DocumentKey, name: &str) -> Ran {
    refused(format!(
        "{name} is a {}: undo by document is not available for that kind yet",
        DocumentKind::of_key(key).as_str()
    ))
}

/// Every kind's [`StepHistory`].
pub(crate) fn step_histories() -> impl Iterator<Item = &'static dyn StepHistory> {
    document_kinds()
        .into_iter()
        .filter_map(|kind| kind.step_history())
}

/// The [`AgentSteps`] of the kind that holds the document at `path`; `None`
/// when no document whose steps go back is loaded there.
pub(crate) fn agent_steps_at(app: &Signex, path: &Path) -> Option<&'static dyn AgentSteps> {
    document_kind_at(app, path)?.agent_steps(app, path)
}
