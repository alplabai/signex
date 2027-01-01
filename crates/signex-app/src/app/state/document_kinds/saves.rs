//! What the save path all kinds share asks a kind once a save is on its way:
//! how one that waited goes on, and what a finished write leaves behind.
//!
//! Both go by the file's name, not by what is held: the document may have
//! been closed meanwhile. A name no kind claims is a sheet's, as Open and
//! Save As take it.

use std::path::Path;

use iced::Task;
use signex_commands::admission::Subject;

use super::{kinds_claiming, sheet};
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

/// How a waiting save of `path` goes on.
pub(crate) fn waiting_save_of(path: &Path) -> WaitingSave {
    kinds_claiming(path)
        .find_map(|kind| kind.waiting_save())
        .unwrap_or(sheet::begin_waiting_save)
}

/// What a finished write of `path` leaves behind.
pub(crate) fn save_landed_of(path: &Path) -> SaveLanded {
    kinds_claiming(path)
        .find_map(|kind| kind.save_landed())
        .unwrap_or(DocumentState::sheet_save_landed)
}
