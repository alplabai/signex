//! The copies of a renamed folder's closed documents: their moves are recorded
//! before the folder goes, made once it went, and taken back when it did not.

use signex_io::{
    ClosedCopy, EffectScope, FolderMoves, OwedMoveNames, RecordedMove, RecoveryNames, RecoveryNote,
    RecoveryRefusal, StoreKey,
};

use super::Work;
use super::case_rule::document_path;
use super::records::{key_of, record_name};

impl Work<'_> {
    pub(super) fn record_folder_moves(
        &mut self,
        scope: &EffectScope,
        moves: &FolderMoves,
    ) -> Vec<RecordedMove> {
        let mut recorded = Vec::new();
        for closed in &moves.copies {
            let Some(from) = self.find_copy(closed, &moves.owed) else {
                continue;
            };
            let previous = self.owed_to(from);
            // Owed to a document outside the scope: that move's.
            if (previous.as_ref()).is_some_and(|to| !self.writes(scope, to)) {
                continue;
            }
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

    /// Where the record of `from`'s copy leads, when there is one.
    fn owed_to(&self, from: &RecoveryNames) -> Option<StoreKey> {
        let entry = self.settled_entry(&record_name(&self.case.current(from)));
        key_of(&entry.ok()??.new)
    }

    fn writes(&self, scope: &EffectScope, document: &StoreKey) -> bool {
        self.case.is_named(scope.confine().write(), document)
    }

    pub(super) fn take_back_folder_moves(
        &mut self,
        scope: &EffectScope,
        recorded: &[RecordedMove],
    ) -> Result<(), RecoveryRefusal> {
        let mut ends =
            (recorded.iter()).flat_map(|owed| [&owed.to].into_iter().chain(&owed.previous));
        if let Some(outside) = ends.find(|document| !self.writes(scope, document)) {
            return Err(RecoveryRefusal::NotPermitted {
                document: outside.clone(),
            });
        }
        for owed in recorded {
            self.take_back(&owed.from, &owed.to, owed.previous.as_ref());
        }
        Ok(())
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
    /// still owes it from, while the record on disk says so.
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
                    && self.is_owed(&owed.from, closed)
            })
            .map(|owed| &owed.from)
    }

    /// Whether the record of `from`'s copy leads to `closed`, where it was
    /// or where it goes.
    fn is_owed(&self, from: &RecoveryNames, closed: &ClosedCopy) -> bool {
        let record = record_name(&self.case.current(from));
        let Ok(Some(entry)) = self.settled_entry(&record) else {
            return false;
        };
        let ends = closed.from.iter().chain([&closed.to]);
        entry.old == document_path(from.document())
            && self.leads_to(&entry, ends.map(RecoveryNames::document))
    }
}
