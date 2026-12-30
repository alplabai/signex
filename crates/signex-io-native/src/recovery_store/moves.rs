//! A copy follows its document to a new name. The move is recorded first and
//! the record goes last, so one that keeps failing until the app quits is
//! finished by a later run. A copy is never deleted here.

use std::path::Path;

use signex_io::{
    CopyMove, FinishedMoves, MAX_OWED_MOVES_PER_PASS, OwedMove, OwedMoveNames, RecoveryNames,
    RecoveryNote, RecoveryRefusal, StoreKey,
};

use super::Work;
use super::case_rule::{document_path, has_case_variant};
use super::copies::Loser;
use super::folder::Guard;
use super::records::{Entry, record_name};

/// What became of one recorded move.
enum Finished {
    /// This many copies are under their new name, and the record is gone.
    Moved(usize),
    /// Some copy still waits; this many moved.
    StillOwed(usize),
}

/// A copy found under a name of the old document, and the same form of the
/// new one's names.
struct Found {
    copy: String,
    to: String,
    merges_spellings: bool,
}

impl Work<'_> {
    pub(super) fn move_copy(
        &mut self,
        from: &RecoveryNames,
        to: &RecoveryNames,
    ) -> Result<CopyMove, RecoveryRefusal> {
        // A copy still under an old name is brought to the current one first.
        // If that fails the move stays owed.
        if let Err(refusal) = self.adopt(from) {
            self.record_or_note(from, to.document());
            return Err(refusal);
        }
        // Only the current name: a copy `adopt` left because it may be
        // another file's is not this document's to move.
        let (copy, target) = (self.case.current(from), self.case.current(to));
        if copy == target || !self.folder.is_file(&copy) {
            // A record would only mislead.
            self.forget(&copy);
            return Ok(CopyMove::NothingToMove);
        }
        self.record_or_note(from, to.document());
        let moved = match self.folder.move_new(&copy, &target, Guard::Look) {
            Ok(()) => CopyMove::Landed,
            Err(why) if why.is_missing() => CopyMove::NothingToMove,
            Err(why) if why.is_taken() && self.folder.is_file(&target) => {
                self.adopt_one(&target, &copy, to.document(), Loser::SetAside)?;
                CopyMove::TakenResolved
            }
            Err(why) => {
                return Err(RecoveryRefusal::NotMoved {
                    copy,
                    to: target,
                    why: why.text,
                });
            }
        };
        let done = Entry::of(from.document(), to.document());
        self.forget_if(record_name(&copy), |entry| *entry == done);
        Ok(moved)
    }

    /// Forget the move of `from`'s copy while it leads to one of `targets`.
    pub(super) fn forget_move(&mut self, from: &RecoveryNames, targets: &[StoreKey]) {
        let record = record_name(&self.case.current(from));
        // The volumes are asked without the lock; a record that changed since
        // it was read is another move, and stays.
        match self.settled_entry(&record) {
            Ok(Some(entry)) if self.leads_to(&entry, targets.iter()) => {
                self.forget_if(record, |now| *now == entry);
            }
            Ok(_) => {}
            Err(why) => self.note_unreadable(record, why),
        }
    }

    /// Finish `moves`, those owed to `into` alone when it is given. `seed`
    /// says where a pass over too many starts, so moves that keep failing
    /// cannot fill every pass.
    pub(super) fn finish_moves(
        &mut self,
        mut moves: Vec<OwedMoveNames>,
        into: Option<&StoreKey>,
        seed: u64,
    ) -> FinishedMoves {
        // Every record is still owed, one that cannot be read included.
        let owed = match into.map(document_path) {
            Some(into) => {
                moves.retain(|owed| {
                    (self.case).is_same_document(&document_path(owed.to.document()), &into)
                });
                moves.len()
            }
            None => (self.records().map(|records| records.len())).unwrap_or(moves.len()),
        };
        if moves.len() > MAX_OWED_MOVES_PER_PASS {
            moves.sort_by(|a, b| a.record.cmp(&b.record));
            let start = usize::try_from(seed % moves.len() as u64).unwrap_or_default();
            moves.rotate_left(start);
        }
        if owed > MAX_OWED_MOVES_PER_PASS {
            self.notes.push(RecoveryNote::LeftForNextPass {
                owed,
                left: owed - moves.len().min(MAX_OWED_MOVES_PER_PASS),
            });
        }
        let mut report = FinishedMoves::default();
        for owed in moves.into_iter().take(MAX_OWED_MOVES_PER_PASS) {
            let entry = Entry::of(owed.from.document(), owed.to.document());
            match self.entry(&owed.record) {
                Ok(Some(now)) if now == entry => {}
                Ok(_) => continue,
                Err(why) => {
                    self.note_unreadable(owed.record, why);
                    continue;
                }
            }
            match self.finish_one(&owed, &entry) {
                Finished::Moved(copies) => report.moved += copies,
                Finished::StillOwed(copies) => {
                    report.moved += copies;
                    report.failed.push(OwedMove {
                        record: owed.record,
                        from: owed.from.document().clone(),
                        to: owed.to.document().clone(),
                    });
                }
            }
        }
        report
    }

    /// Finish one recorded move. No volume is asked for its case rule, since
    /// the first pass holds the first frame: a copy found under a name of the
    /// old document moves to the same form of the new one, and the next open
    /// brings it to the current name.
    fn finish_one(&mut self, owed: &OwedMoveNames, entry: &Entry) -> Finished {
        let found = self.copies_to_carry(&owed.from, &owed.to);
        // Only a document that lives at the new path, and no longer at the
        // old one, owns the move; the folder may have come back.
        if !found.is_empty() && !document_moved(&entry.old, &entry.new) {
            self.notes.push(RecoveryNote::MoveDropped {
                from: owed.from.document().clone(),
                to: owed.to.document().clone(),
            });
            self.forget_if(owed.record.clone(), |now| now == entry);
            return Finished::Moved(0);
        }
        let mut moved = 0;
        let all = found.len();
        for copy in found {
            match self.carry_one(&copy, owed.to.document()) {
                Ok(()) => moved += 1,
                Err(refusal) => self.notes.push(RecoveryNote::StillOwed {
                    copy: copy.copy,
                    to: copy.to,
                    refusal,
                }),
            }
        }
        if moved < all {
            return Finished::StillOwed(moved);
        }
        self.forget_if(owed.record.clone(), |now| now == entry);
        Finished::Moved(moved)
    }

    /// The copies under a name of `from` that are its document's own.
    fn copies_to_carry(&mut self, from: &RecoveryNames, to: &RecoveryNames) -> Vec<Found> {
        let mut found: Vec<Found> = Vec::new();
        for (old, new) in from.forms().iter().zip(to.forms()) {
            // A name of the new document too is not an old one.
            let is_new = found.iter().all(|known| known.copy != old.name);
            if is_new && old.name != new.name && self.folder.is_file(&old.name) {
                found.push(Found {
                    copy: old.name.clone(),
                    to: new.name.clone(),
                    merges_spellings: old.merges_spellings,
                });
            }
        }
        let merged = found.iter().any(|copy| copy.merges_spellings);
        if !merged || !has_case_variant(&document_path(from.document())) {
            return found;
        }
        // Its own file is offered a copy that stays, when it opens.
        let (left, own) = found.into_iter().partition(|copy| copy.merges_spellings);
        self.note_left(left, from.document());
        own
    }

    fn note_left(&mut self, left: Vec<Found>, document: &StoreKey) {
        let note = |found: Found| RecoveryNote::MayBelongToAnother {
            document: document.clone(),
            copy: found.copy,
        };
        self.notes.extend(left.into_iter().map(note));
    }

    fn carry_one(&mut self, found: &Found, document: &StoreKey) -> Result<(), RecoveryRefusal> {
        match (self.folder).move_new(&found.copy, &found.to, Guard::Look) {
            Ok(()) => Ok(()),
            Err(why) if why.is_taken() && self.folder.is_file(&found.to) => {
                self.adopt_one(&found.to, &found.copy, document, Loser::SetAside)
            }
            Err(why) => Err(RecoveryRefusal::NotMoved {
                copy: found.copy.clone(),
                to: found.to.clone(),
                why: why.text,
            }),
        }
    }
}

/// Whether the document moved from `old` to `new`: a file is at `new` and
/// none is left at `old`, or both name one file (a case-only rename).
fn document_moved(old: &Path, new: &Path) -> bool {
    if !new.is_file() {
        return false;
    }
    if !old.exists() {
        return true;
    }
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    real(old).is_some() && real(old) == real(new)
}
