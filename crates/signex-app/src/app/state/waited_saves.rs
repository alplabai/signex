//! The saves that waited: behind a store write of their file, for the bind of
//! their folder, or for the read after a lost write (write-ledger.md, Stage
//! C). What goes on, in which order, and why one does not. The app side is
//! `handlers/document_files/save_port.rs`.

use std::path::{Path, PathBuf};

use anyhow::Result;

use super::DocumentState;
use crate::app::path_ops::PathOpId;
use crate::persist::{AskedSave, ContentHash, QueuedAfter, SeenVersion};

/// How the save queued behind a write goes on.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum QueuedNext {
    /// It begins now, checked again; path operations registered from this
    /// mark on wait for it.
    Begins(AskedSave, PathOpId),
    /// The write before it was not answered, so it does not run.
    Refused(AskedSave),
}

/// The store writes of `ended` are over. In this order: `land` takes their
/// result, so that a queued save is checked against what it left; then each
/// save queued behind one goes on through `run`. Its token is released
/// (`hand_over`, [`DocumentState::queued_save_handed_over`]) only then, once
/// its own job holds one or it was refused, so a rename or a quit that waits
/// never sees a gap between the two.
pub(crate) fn land_then_queued<H, T>(
    host: &mut H,
    ended: Vec<(PathBuf, QueuedAfter)>,
    land: impl FnOnce(&mut H) -> T,
    run: impl Fn(&mut H, QueuedNext) -> T,
    hand_over: impl Fn(&mut H, &Path),
) -> Vec<T> {
    let mut works = vec![land(host)];
    for (path, after) in ended {
        match after {
            QueuedAfter::None => {}
            QueuedAfter::Runs(asked, mark) => {
                let before = PathOpId::from_mark(mark);
                works.push(run(host, QueuedNext::Begins(asked, before)));
                hand_over(host, &path);
            }
            QueuedAfter::Refused(asked) => works.push(run(host, QueuedNext::Refused(asked))),
        }
    }
    works
}

impl DocumentState {
    /// The store write of the document at `path` ended, as
    /// [`Self::store_save_ended`]. One that is on disk (`is_written`) needs
    /// no read first any more: a Save As may have replaced a file whose own
    /// save was lost.
    pub(crate) fn store_document_ended(
        &mut self,
        path: &Path,
        is_written: bool,
        lost: Option<ContentHash>,
        seen: Option<SeenVersion>,
    ) -> QueuedAfter {
        let after = self.store_save_ended(path, lost, seen);
        if is_written {
            self.store_save_landed(path);
        }
        after
    }

    /// Whether the save `asked`, which waited for its folder's bind, goes on.
    /// Refused when the folder was: run again it would ask for the same bind
    /// once more, without end. The save records hold the reason then.
    pub(crate) fn resume_after_bind(
        &mut self,
        asked: &AskedSave,
        save_as_from: Option<&Path>,
    ) -> Result<()> {
        let (path, asked_by) = asked;
        let place = self.save_place(path, save_as_from);
        if !self.is_loose_place_refused(&place) {
            return Ok(());
        }
        let refusal = self.unbound_save(path, &place, asked_by);
        self.store_save_failed(path.clone(), format!("{refusal:#}"));
        Err(refusal)
    }

    /// The read after the lost write of `path` answered. A file that could
    /// not be read is not written over: the save is refused, and the next one
    /// reads first again.
    pub(crate) fn lost_save_verified(
        &mut self,
        path: &Path,
        read: Result<Option<ContentHash>, String>,
    ) -> Result<(), String> {
        match read {
            Ok(found) => {
                self.lost_save_read(path, found);
                Ok(())
            }
            Err(why) => {
                let why = format!("after its lost save the file could not be read: {why}");
                self.store_save_failed(path.to_path_buf(), why.clone());
                Err(why)
            }
        }
    }
}

#[cfg(test)]
#[path = "waited_saves_tests.rs"]
mod tests;
