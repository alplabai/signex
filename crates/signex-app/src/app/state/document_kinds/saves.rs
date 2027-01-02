//! What the save path all kinds share asks a kind once a save is on its way:
//! how one that waited goes on, and what a finished write leaves behind.
//!
//! What is held decides first: a sheet that already has another kind's name
//! is saved as the sheet it is. With nothing held the file's name decides, as
//! the document may have been closed meanwhile. A name no kind claims is a
//! sheet's, as Open and Save As take it. A name of a kind that is not saved
//! this way has no answer: it is never taken for a sheet's.

use std::path::Path;

use iced::Task;
use signex_commands::admission::Subject;

use super::{OpenDocumentKind, kinds_claiming, not_saved_by_path, sheet};
use crate::app::path_ops::PathOpId;
use crate::app::state::DocumentState;
use crate::app::{Message, Signex};

/// Begin a save that waited behind another write, or for its folder. With
/// the mark of the path operations it was queued before, when it was.
pub(crate) type WaitingSave =
    fn(&mut Signex, &Path, Subject, Option<PathOpId>) -> anyhow::Result<Task<Message>>;

/// The file now holds the document as it was at a revision. Whether that is
/// still what the document holds, so that it is saved.
pub(crate) type SaveLanded = fn(&mut DocumentState, &Path, u64) -> bool;

/// How a waiting save of `path` goes on; `None` for a kind whose saves never
/// wait there.
fn waiting_save_of(docs: &DocumentState, path: &Path) -> Option<WaitingSave> {
    let sheets: WaitingSave = sheet::begin_waiting_save;
    of_holding_kind(docs, path, sheets, |kind| kind.waiting_save())
}

/// How the waiting save of `path` goes on, or that it has nothing to write:
/// `was_queued` behind a write, which saved the document, and closed since
/// (`is_held`, asked only then). Any other save no kind takes is refused.
pub(crate) fn resumed_save_of(
    docs: &DocumentState,
    path: &Path,
    was_queued: bool,
    is_held: impl FnOnce() -> bool,
) -> anyhow::Result<Option<WaitingSave>> {
    match waiting_save_of(docs, path) {
        Some(begin) => Ok(Some(begin)),
        None if was_queued && !is_held() => Ok(None),
        None => Err(not_saved_by_path()),
    }
}

/// What a finished write of `path` leaves behind; `None` for a kind whose own
/// slice takes the answer of its writes.
pub(crate) fn save_landed_of(docs: &DocumentState, path: &Path) -> Option<SaveLanded> {
    let sheets: SaveLanded = DocumentState::sheet_save_landed;
    of_holding_kind(docs, path, sheets, |kind| kind.save_landed())
}

/// The sheet's answer `sheets` when a sheet is held at `path`, whatever its
/// name, else [`of_claiming_kind`]. A document held by the kind that claims
/// the name goes first, so a sheet never takes the answer of its write.
pub(super) fn of_holding_kind<T>(
    docs: &DocumentState,
    path: &Path,
    sheets: T,
    ask: impl Fn(&'static dyn OpenDocumentKind) -> Option<T>,
) -> Option<T> {
    let is_held_by_claimer = || kinds_claiming(path).any(|kind| kind.status(docs, path).is_some());
    if docs.engines.contains_key(path) && !is_held_by_claimer() {
        return Some(sheets);
    }
    of_claiming_kind(path, sheets, ask)
}

/// What `ask` answers for the kind that claims `path`, or the sheet's answer
/// `sheets` for a name no kind claims.
pub(super) fn of_claiming_kind<T>(
    path: &Path,
    sheets: T,
    ask: impl Fn(&'static dyn OpenDocumentKind) -> Option<T>,
) -> Option<T> {
    let mut claiming = kinds_claiming(path).peekable();
    if claiming.peek().is_none() {
        return Some(sheets);
    }
    claiming.find_map(ask)
}
