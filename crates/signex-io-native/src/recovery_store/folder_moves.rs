//! The copies of a renamed folder's closed documents: their moves are recorded
//! before the folder goes, made once it went, and taken back when it did not.

use signex_io::{
    ClosedCopy, FolderMoves, OwedMoveNames, RecordedMove, RecoveryNames, RecoveryNote,
};

use super::Work;
use super::case_rule::document_path;
use super::records::record_name;

impl Work<'_> {
    pub(super) fn record_folder_moves(&mut self, moves: &FolderMoves) -> Vec<RecordedMove> {
        let mut recorded = Vec::new();
        for closed in &moves.copies {
            let Some(from) = self.find_copy(closed, &moves.owed) else {
                continue;
            };
            let copy = self.case.current(from);
            let previous = (moves.owed.iter())
                .find(|owed| self.case.current(&owed.from) == copy)
                .map(|owed| owed.to.document().clone());
            let to = closed.to.document();
            match self.record(from, to) {
                Ok(()) => recorded.push(RecordedMove {
                    from: from.clone(),
                    to: to.clone(),
                    previous,
                }),
                Err(refusal) => self.notes.push(RecoveryNote::WentOnWithout(refusal)),
            }
        }
        recorded
    }

    pub(super) fn take_back_folder_moves(&mut self, recorded: &[RecordedMove]) {
        for owed in recorded {
            match &owed.previous {
                Some(previous) => self.record_or_note(&owed.from, previous),
                None => self.forget_move(&owed.from, std::slice::from_ref(&owed.to)),
            }
        }
    }

    pub(super) fn carry_folder_moves(&mut self, moves: &FolderMoves) {
        for closed in &moves.copies {
            let Some(from) = self.find_copy(closed, &moves.owed) else {
                continue;
            };
            let copy = self.case.current(from);
            if let Err(refusal) = self.move_copy(from, &closed.to) {
                let document = closed.from.first().unwrap_or(from).document();
                self.notes.push(RecoveryNote::NotCarried {
                    document: document.clone(),
                    to: closed.to.document().clone(),
                    copy,
                    refusal,
                });
            }
        }
    }

    /// The names the document's copy is filed under now: those of the first
    /// spelling that leads to it, or those of the document an earlier move
    /// still owes it from.
    fn find_copy<'n>(
        &mut self,
        closed: &'n ClosedCopy,
        owed: &'n [OwedMoveNames],
    ) -> Option<&'n RecoveryNames> {
        for spelled in &closed.from {
            if let Err(refusal) = self.adopt(spelled) {
                self.notes.push(RecoveryNote::WentOnWithout(refusal));
            }
            if self.folder.is_file(&self.case.current(spelled)) {
                return Some(spelled);
            }
        }
        let own = self.case.current(closed.from.first()?);
        owed.iter()
            .find(|owed| {
                self.case.current(&owed.to) == own
                    && self.folder.is_file(&self.case.current(&owed.from))
            })
            .map(|owed| &owed.from)
    }
}
