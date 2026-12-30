//! One document's copy: written, removed, read, and brought from the name an
//! older build filed it under to the current one. Of two copies only the
//! newest is offered; the other stays on disk, set aside or where it was.

use signex_io::{ReadCopy, RecoveryNames, RecoveryNote, RecoveryRefusal, StoreKey};

use super::Work;
use super::case_rule::{document_path, has_case_variant};
use super::folder::{Guard, Why};

/// What a copy is called that a newer one of the same document displaced:
/// `.older`, `.older.1`, ... `.older.99`, the first that is free.
const SET_ASIDE_EXTENSION: &str = "older";
const SET_ASIDE_NAMES: u32 = 100;

/// Which copy gives way when the one already at the name is the newer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Loser {
    /// It keeps its old name.
    Stays,
    /// It is set aside, since its document moved away from that name.
    SetAside,
}

impl Work<'_> {
    pub(super) fn write(&self, names: &RecoveryNames, bytes: &[u8]) -> Result<(), RecoveryRefusal> {
        let copy = self.case.current(names);
        self.folder
            .write(&copy, bytes)
            .map_err(|why| RecoveryRefusal::NotWritten {
                copy,
                why: why.text,
            })
    }

    pub(super) fn remove(&mut self, names: &RecoveryNames) -> Result<(), RecoveryRefusal> {
        let copy = self.case.current(names);
        if let Err(why) = self.folder.remove(&copy) {
            return Err(RecoveryRefusal::NotRemoved {
                copy,
                why: why.text,
            });
        }
        // No copy is left to move.
        self.forget(&copy);
        Ok(())
    }

    pub(super) fn read(&self, names: &RecoveryNames) -> Result<ReadCopy, RecoveryRefusal> {
        let copy = self.case.current(names);
        match self.folder.read(&copy) {
            Ok(bytes) => Ok(ReadCopy { name: copy, bytes }),
            Err(why) if why.is_missing() => Err(RecoveryRefusal::CopyMissing {
                copy,
                why: why.text,
            }),
            Err(why) => Err(RecoveryRefusal::CopyUnreadable {
                copy,
                why: why.text,
            }),
        }
    }

    /// Bring a copy filed under any other name of the document to its
    /// current one. A copy under a name that merges spellings stays where it
    /// is while another file has one of them: it could be that file's.
    pub(super) fn adopt(&mut self, names: &RecoveryNames) -> Result<(), RecoveryRefusal> {
        let document = document_path(names.document());
        let ignores_case = self.case.ignores_case(&document);
        let current = names.current(ignores_case);
        for old in names.candidates(ignores_case) {
            if old.name == current.name || !self.folder.is_file(&old.name) {
                continue;
            }
            if old.merges_spellings && !current.merges_spellings && has_case_variant(&document) {
                self.notes.push(RecoveryNote::MayBelongToAnother {
                    document: names.document().clone(),
                    copy: old.name.clone(),
                });
                continue;
            }
            self.adopt_one(&current.name, &old.name, names.document(), Loser::Stays)?;
        }
        Ok(())
    }

    /// Bring the copy at `old` to `current`, where a newer one stays and an
    /// older one is set aside first.
    pub(super) fn adopt_one(
        &mut self,
        current: &str,
        old: &str,
        document: &StoreKey,
        loser: Loser,
    ) -> Result<(), RecoveryRefusal> {
        // A dangling link there is no copy to weigh; the move refuses it.
        if self.folder.metadata(current).is_ok() {
            if self.folder.is_same_file(old, current) {
                return self.drop_second_name(old, current);
            }
            if self.is_newer(old, current) {
                self.set_aside(current, current, old, document)?;
            } else {
                return match loser {
                    Loser::SetAside => self.set_aside(old, current, current, document),
                    Loser::Stays => {
                        self.notes.push(RecoveryNote::LeftUnderOldName {
                            document: document.clone(),
                            copy: old.to_string(),
                        });
                        Ok(())
                    }
                };
            }
        }
        self.move_new(old, current, Guard::Look)
            .map_err(|why| RecoveryRefusal::NotAdopted {
                copy: old.to_string(),
                to: current.to_string(),
                why: why.text,
            })
    }

    /// [`Folder::move_new`](super::folder::Folder::move_new), with a note
    /// when the old name could not go.
    pub(super) fn move_new(&mut self, from: &str, to: &str, guard: Guard) -> Result<(), Why> {
        if let Some(why) = self.folder.move_new(from, to, guard)? {
            self.notes.push(RecoveryNote::LeftWithTwoNames {
                copy: from.to_string(),
                to: to.to_string(),
                why: why.text,
            });
        }
        Ok(())
    }

    /// Both names are one file: the content is kept under `current`.
    fn drop_second_name(&self, second: &str, current: &str) -> Result<(), RecoveryRefusal> {
        self.folder
            .remove(second)
            .map_err(|why| RecoveryRefusal::SecondNameNotDropped {
                second: second.to_string(),
                copy: current.to_string(),
                why: why.text,
            })
    }

    /// Whether the copy at `one` was written after the one at `other`; not
    /// when either time cannot be read.
    fn is_newer(&self, one: &str, other: &str) -> bool {
        let written = |name| self.folder.written(name).ok();
        written(one)
            .zip(written(other))
            .is_some_and(|(one, other)| one > other)
    }

    /// Give the copy `older` the first free set-aside name beside `beside`;
    /// `newer` is the copy that stays.
    fn set_aside(
        &mut self,
        older: &str,
        beside: &str,
        newer: &str,
        document: &StoreKey,
    ) -> Result<(), RecoveryRefusal> {
        for aside in aside_names(beside) {
            match self.move_new(older, &aside, Guard::Claim) {
                Ok(()) => {
                    self.notes.push(RecoveryNote::SetAside {
                        document: document.clone(),
                        older: older.to_string(),
                        newer: newer.to_string(),
                        aside,
                    });
                    return Ok(());
                }
                Err(why) if why.is_taken() => {}
                Err(why) if why.is_missing() => {
                    return Err(RecoveryRefusal::SetAsideGone {
                        copy: older.to_string(),
                    });
                }
                Err(why) => {
                    return Err(RecoveryRefusal::NotSetAside {
                        copy: older.to_string(),
                        beside: beside.to_string(),
                        why: why.text,
                    });
                }
            }
        }
        Err(RecoveryRefusal::NoFreeName {
            copy: beside.to_string(),
        })
    }
}

fn aside_names(beside: &str) -> impl Iterator<Item = String> {
    let first = format!("{beside}.{SET_ASIDE_EXTENSION}");
    (0..SET_ASIDE_NAMES).map(move |n| match n {
        0 => first.clone(),
        n => format!("{first}.{n}"),
    })
}
