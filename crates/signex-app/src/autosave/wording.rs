//! What the refusals and notes of the recovery store say in the Messages
//! panel. The store answers in file names; the folder is added here. A
//! failure leads with its reason and ends with the path: the panel cuts a
//! long line, and a long recovery path must not hide the system's error.

use std::path::{Path, PathBuf};

use signex_io::{RecoveryNote, RecoveryRefusal, StoreKey, TempFileKept};

/// What the store was doing, where one answer reads differently by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Finishing the recorded moves of an earlier run.
    FinishMoves,
    /// Removing stranded temp files.
    Sweep,
    /// The copy of one document, or of the closed documents of a folder.
    Copies,
}

/// The path a document's key was made of.
pub(crate) fn document_path(document: &StoreKey) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(document.root_bytes()).into_owned())
}

fn shown(document: &StoreKey) -> String {
    document_path(document).display().to_string()
}

pub(crate) fn refusal(dir: &Path, step: Step, refusal: &RecoveryRefusal) -> String {
    use RecoveryRefusal as R;
    let at = |name: &str| dir.join(name).display().to_string();
    match refusal {
        R::NotWritten { copy, why } => {
            format!("{why}: could not write recovery copy {}", at(copy))
        }
        R::NotRemoved { copy, why } => {
            format!("{why}: could not remove recovery copy {}", at(copy))
        }
        R::NotMoved { copy, to, why } => {
            let (copy, to) = (at(copy), at(to));
            format!("could not move recovery copy {copy} to {to}: {why}")
        }
        R::NotAdopted { copy, to, why } => {
            let (copy, to) = (at(copy), at(to));
            format!("{why}: could not move recovery copy {copy} to {to}")
        }
        R::NotSetAside { copy, beside, why } => {
            let (copy, beside) = (at(copy), at(beside));
            format!("{why}: could not set aside recovery copy {copy} beside {beside}")
        }
        R::SetAsideGone { copy } => {
            format!("the recovery copy {} to set aside is gone", at(copy))
        }
        R::NoFreeName { copy } => {
            format!("no free name to set aside the recovery copy {}", at(copy))
        }
        R::SecondNameNotDropped { second, copy, why } => {
            let (second, copy) = (at(second), at(copy));
            format!("{why}: could not drop the second name {second} of recovery copy {copy}")
        }
        other => refusal_of_no_copy(dir, step, other),
    }
}

/// The refusals about a read, a record or the folder itself.
fn refusal_of_no_copy(dir: &Path, step: Step, refusal: &RecoveryRefusal) -> String {
    use RecoveryRefusal as R;
    let at = |name: &str| dir.join(name).display().to_string();
    match refusal {
        R::CopyMissing { copy, why } | R::CopyUnreadable { copy, why } => {
            format!("{why}: could not read recovery copy {}", at(copy))
        }
        R::AgeUnreadable { copy, why } => {
            format!("{why}: could not read the age of {}", at(copy))
        }
        R::DocumentUnreadable { document, why } => format!(
            "{why}: could not read {} to compare its recovery copy",
            shown(document)
        ),
        R::RecordNotWritten { record, why } => format!(
            "{why}: could not journal the recovery copy move from {}",
            at(record)
        ),
        R::RecordNotEncoded { why } => format!("pending move not saved: {why}"),
        R::FolderUnusable { why } => {
            let dir = dir.display();
            match step {
                Step::FinishMoves => {
                    format!("{why}: could not list {dir} to finish pending recovery copy moves")
                }
                Step::Sweep => format!("{why}: could not list recovery folder {dir}"),
                Step::Copies => format!("{why}: could not use recovery folder {dir}"),
            }
        }
        R::NotPermitted { document } => format!(
            "the recovery copy of {} is not this request's to use",
            shown(document)
        ),
        R::StoreNotPermitted => format!(
            "all the copies in recovery folder {} are not this request's to use",
            dir.display()
        ),
        other => format!("the recovery store refused: {other:?}"),
    }
}

/// What the sweep says of its first failure.
pub(crate) fn temp_file_kept(dir: &Path, kept: &TempFileKept) -> String {
    let why = &kept.why;
    match &kept.name {
        Some(name) => {
            let file = dir.join(name);
            format!(
                "{why}: could not remove stranded temp file {}",
                file.display()
            )
        }
        None => format!(
            "{why}: could not read an entry of recovery folder {}",
            dir.display()
        ),
    }
}

pub(crate) fn note(dir: &Path, step: Step, note: &RecoveryNote) -> String {
    use RecoveryNote as N;
    let at = |name: &str| dir.join(name).display().to_string();
    match note {
        N::SetAside {
            document,
            older,
            newer,
            aside,
        } => format!(
            "The recovery copy {} of {} was older than {}; it was kept as {}.",
            at(older),
            shown(document),
            at(newer),
            at(aside)
        ),
        N::LeftUnderOldName { document, copy } => format!(
            "The recovery copy {} (an older key of {}) was left on disk: a copy already sits \
             under the current key.",
            at(copy),
            shown(document)
        ),
        N::MayBelongToAnother { document, copy } if step == Step::FinishMoves => format!(
            "The recovery copy {} may belong to a file that differs from {} only in case; it \
             was not moved.",
            at(copy),
            shown(document)
        ),
        N::MayBelongToAnother { document, copy } => format!(
            "The recovery copy {} may belong to {} or to an existing file that spells it \
             differently up to case; it was left where it is.",
            at(copy),
            shown(document)
        ),
        N::UnmatchedName { document, copy } => format!(
            "The recovery copy {} is named like {} but is not filed under any key of it; it was \
             not offered.",
            at(copy),
            shown(document)
        ),
        N::WentOnWithout(without) => refusal(dir, step, without),
        other => note_of_a_move(dir, step, other),
    }
}

/// The notes about recorded moves.
fn note_of_a_move(dir: &Path, step: Step, note: &RecoveryNote) -> String {
    use RecoveryNote as N;
    let at = |name: &str| dir.join(name).display().to_string();
    match note {
        N::RecordUnreadable { record, why } => format!(
            "The pending recovery copy move {} could not be read ({why}); it was left.",
            at(record)
        ),
        N::RecordNotCleared { record, why } if step == Step::FinishMoves => {
            format!("{why}: could not clear {}", at(record))
        }
        N::RecordNotCleared { record, why } => format!(
            "{why}: could not clear the finished move entry {}",
            at(record)
        ),
        N::LeftWithTwoNames { copy, to, why } => {
            format!("{why}: {} now also exists as {}", at(copy), at(to))
        }
        N::MoveDropped { from, to } => format!(
            "The pending move of the recovery copy of {} was dropped: {} is not where the \
             document moved to. The copy stays under its old name.",
            shown(from),
            shown(to)
        ),
        N::StillOwed {
            copy,
            to,
            refusal: why,
        } => {
            let why = match why {
                RecoveryRefusal::NotMoved { why, .. } => why.clone(),
                other => refusal(dir, step, other),
            };
            let (copy, to) = (at(copy), at(to));
            format!("{why}: the recovery copy {copy} is still owed a move to {to}; retried.")
        }
        N::LeftForNextPass { owed, left } => format!(
            "{owed} pending recovery copy moves are journalled; {left} were left for the next \
             start."
        ),
        N::NotCarried {
            document,
            to,
            copy,
            refusal: why,
        } => format!(
            "The recovery copy of {} was not carried to {}: {}. It was kept as {}.",
            shown(document),
            shown(to),
            refusal(dir, step, why),
            at(copy)
        ),
        other => format!("The recovery store reported: {other:?}"),
    }
}
