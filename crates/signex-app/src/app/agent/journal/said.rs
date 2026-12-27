//! What Messages says of a journal line, by what is known of it (IO grant
//! series S4): refused before any write, so certainly not written; written,
//! with a rotation that failed after it; or not known either way, "Journal
//! write could not be confirmed". A line is never said to be unwritten
//! unless it certainly was not. See `docs/AGENT_JOURNALS.md`, "Failures".

use std::path::{Path, PathBuf};

use signex_io::{Appended, Failure, JournalOutcome, NotAppended};

use super::append::Journal;

/// The lead of every Messages line about a journal write whose outcome is
/// not known (Hakan 2026-12-21).
pub(crate) const UNCONFIRMED: &str = "Journal write could not be confirmed";

/// Why a line is not written when its journal is out of reach: the
/// refused reference's words, also for a project with no bind. It names no
/// bind state (Hakan 2026-12-21, 2026-12-22).
pub(crate) const UNREACHABLE: &str =
    "the journal cannot be reached within the permitted project folder";

/// What is said of one append's outcome, if anything.
pub(crate) fn said_of_outcome(
    folder: &Path,
    journal: Journal,
    outcome: JournalOutcome,
) -> Option<String> {
    match outcome {
        Ok(Appended { rotation, cleanup }) => {
            let rotation =
                rotation.map(|failure| rotation_failed(folder, journal, &failure_words(&failure)));
            let cleanup =
                cleanup.map(|failure| leftover_kept(folder, journal, &failure_words(&failure)));
            match (rotation, cleanup) {
                (Some(rotation), Some(cleanup)) => Some(format!("{rotation}; {cleanup}")),
                (rotation, cleanup) => rotation.or(cleanup),
            }
        }
        Err(NotAppended::Refused(failure)) => {
            Some(not_written(folder, journal, &failure_words(&failure)))
        }
        Err(NotAppended::Unconfirmed(failure)) => {
            Some(unconfirmed(folder, journal, &failure_words(&failure)))
        }
    }
}

/// A line of `journal` in `folder` refused before any byte of it was
/// written, and why.
pub(crate) fn not_written(folder: &Path, journal: Journal, why: &str) -> String {
    format!(
        "a line for {} was not written: {why}",
        path_of(folder, journal).display()
    )
}

/// A line of `journal` in `folder` whose write may or may not have landed.
pub(crate) fn unconfirmed(folder: &Path, journal: Journal, why: &str) -> String {
    format!(
        "{UNCONFIRMED} for {}: {why}",
        path_of(folder, journal).display()
    )
}

/// A line of `journal` in `folder` that was written, and why the journal
/// was then not kept to its line limit.
fn rotation_failed(folder: &Path, journal: Journal, why: &str) -> String {
    format!(
        "a line for {} was written, but the journal was not kept to its line limit: {why}",
        path_of(folder, journal).display()
    )
}

/// A line of `journal` in `folder` that was written, and why the temporary
/// file an interrupted rotation of it left was not removed (#4173).
fn leftover_kept(folder: &Path, journal: Journal, why: &str) -> String {
    format!(
        "a line for {} was written, but the temporary file an interrupted rotation \
         of it left was not removed: {why}",
        path_of(folder, journal).display()
    )
}

fn path_of(folder: &Path, journal: Journal) -> PathBuf {
    folder
        .join(signex_io::JOURNAL_FOLDER)
        .join(journal.file_name())
}

/// Why a journal could not be read, in Messages' words; as for a write, a
/// refused reference names no bind.
pub(crate) fn read_failure_words(failure: &Failure) -> String {
    match failure {
        Failure::LinkAtName => "the journal is a symbolic link or has multiple hard links".into(),
        Failure::RefusedReference | Failure::NotBound => UNREACHABLE.into(),
        other => crate::app::store_failure::failure_text(
            other,
            "the project's folder",
            "the journal could not be read",
        ),
    }
}

/// The journal of `journal` in `folder` could not be read, and `why`. The
/// reason comes before the path, so a Messages line cut at its length
/// limit still says it.
pub(crate) fn unread(folder: &Path, journal: Journal, why: &str) -> String {
    format!(
        "the journal could not be read: {why} ({})",
        path_of(folder, journal).display()
    )
}

/// Why, in Messages' words. A refused reference names no bind: it says the
/// journal is out of reach, never whether a folder is bound (Hakan
/// 2026-12-21).
pub(super) fn failure_words(failure: &Failure) -> String {
    match failure {
        Failure::LinkAtName => {
            "the journal or its lock file is a symbolic link or has multiple hard links".into()
        }
        Failure::RefusedReference | Failure::NotBound => UNREACHABLE.into(),
        // The sink's wait for the journals' lock reached the cutoff (#4223).
        Failure::TimedOut => {
            "the time allowed for the journal ran out before it could be written".into()
        }
        other => crate::app::store_failure::failure_text(
            other,
            "the project's folder",
            "the journal sink could not write it",
        ),
    }
}
