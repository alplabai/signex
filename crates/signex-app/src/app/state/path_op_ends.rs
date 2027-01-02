//! When a rename, a re-point or a delete stops, as rules over what its
//! worker read and what the store answered. The reads, the store and the
//! words are the worker's (`path_op_jobs`).

use signex_io::{DiskState, EndReason, Failure, NotDone, OperationOutcome, StoreKey};

use crate::persist::ContentHash;

/// Whether another program changed a file since it was read or last saved as
/// `known`; it holds `read` now. A file nothing is known of was not.
pub(crate) fn is_changed_outside(known: Option<&ContentHash>, read: ContentHash) -> bool {
    known.is_some_and(|known| *known != read)
}

/// What a parent sheet whose references are to follow does to the job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParentEnd {
    /// It is the file that was read: it follows.
    Follows,
    /// It was changed outside, and the move does not start.
    Stops,
    /// It was changed outside. A Save As has written its file already, so the
    /// parent is left out.
    LeftOut,
}

pub(crate) fn parent_end(
    known: Option<&ContentHash>,
    read: ContentHash,
    is_move: bool,
) -> ParentEnd {
    match (is_changed_outside(known, read), is_move) {
        (false, _) => ParentEnd::Follows,
        (true, true) => ParentEnd::Stops,
        (true, false) => ParentEnd::LeftOut,
    }
}

/// Whether a delete may take its target: one inside the project's folder that
/// is no shared library (#139). `is_shared` is asked only of one inside.
pub(crate) fn may_delete(is_inside: bool, is_shared: impl FnOnce() -> bool) -> bool {
    is_inside && !is_shared()
}

/// Why the target of a delete is still there, and what became of the
/// project's entry for it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotDeleted<'a> {
    /// There is no bin to move it to.
    NoBin,
    /// The bin refused it with this reason.
    BinRefused(&'a str),
    /// The store ended without removing it.
    NotRemoved,
    /// The project file could not be written; it lists the target still.
    ProjectNotWritten(&'a NotDone),
    /// The project file was written and could not be read back: it may not
    /// list the target any more.
    ProjectUnknown(&'a NotDone),
    /// The target stayed, and its entry could not be put back.
    EntryNotBack { why: &'a NotDone, back: &'a NotDone },
    /// The removal stopped, at the target or at `other`, which goes with it.
    Stopped {
        other: Option<&'a StoreKey>,
        why: &'a NotDone,
    },
}

/// Why `target`, which `outcome` leaves in place, was not deleted. `project`
/// is the project file's key.
pub(crate) fn why_not_deleted<'a>(
    outcome: &'a OperationOutcome,
    target: &StoreKey,
    project: Option<&StoreKey>,
) -> NotDeleted<'a> {
    let (stopped, why) = match &outcome.ended {
        EndReason::Stopped { key, why } => (key, why),
        EndReason::Unsupported => return NotDeleted::NoBin,
        EndReason::Done => return NotDeleted::NotRemoved,
    };
    if project == Some(stopped) {
        return if *outcome.state(stopped) == DiskState::Unknown {
            NotDeleted::ProjectUnknown(why)
        } else {
            NotDeleted::ProjectNotWritten(why)
        };
    }
    let not_back = (outcome.kept.iter()).find(|(key, _)| Some(key) == project);
    if let Some((_, back)) = not_back {
        return NotDeleted::EntryNotBack { why, back };
    }
    match why {
        NotDone::Failed(Failure::NoBin) => NotDeleted::NoBin,
        NotDone::Failed(Failure::Io(reason)) => NotDeleted::BinRefused(reason),
        _ => NotDeleted::Stopped {
            other: (stopped != target).then_some(stopped),
            why,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(path: &str) -> StoreKey {
        StoreKey::root(path).expect("a key")
    }

    /// The store stopped at `at` for `why`, leaving `kept`.
    fn stopped(at: &str, why: NotDone, kept: Vec<(StoreKey, NotDone)>) -> OperationOutcome {
        let mut outcome = OperationOutcome::unsupported();
        outcome.ended = EndReason::Stopped { key: key(at), why };
        outcome.kept = kept;
        outcome
    }

    fn why(outcome: &OperationOutcome) -> NotDeleted<'_> {
        why_not_deleted(outcome, &key("/target"), Some(&key("/project")))
    }

    #[test]
    fn only_a_known_file_that_differs_was_changed_outside() {
        let (held, other) = (ContentHash::of(b"held"), ContentHash::of(b"other"));
        assert!(!is_changed_outside(None, other));
        assert!(!is_changed_outside(Some(&held), held));
        assert!(is_changed_outside(Some(&held), other));
    }

    /// A move stops before it starts; a Save As has written its file.
    #[test]
    fn a_changed_parent_stops_a_move_and_is_left_out_of_a_save_as() {
        let (held, other) = (ContentHash::of(b"held"), ContentHash::of(b"other"));
        for is_move in [true, false] {
            let same = parent_end(Some(&held), held, is_move);
            assert_eq!(same, ParentEnd::Follows);
        }
        assert_eq!(parent_end(Some(&held), other, true), ParentEnd::Stops);
        assert_eq!(parent_end(Some(&held), other, false), ParentEnd::LeftOut);
    }

    #[test]
    fn a_delete_takes_what_is_inside_and_not_shared() {
        assert!(may_delete(true, || false));
        assert!(!may_delete(true, || true));
        assert!(!may_delete(false, || unreachable!("asked of one outside")));
    }

    #[test]
    fn a_project_file_that_stopped_the_delete_is_told_by_what_is_known_of_it() {
        let mut outcome = stopped("/project", NotDone::Taken, Vec::new());
        assert_eq!(
            why(&outcome),
            NotDeleted::ProjectNotWritten(&NotDone::Taken)
        );
        outcome.disk = vec![(key("/project"), DiskState::Unknown)];
        assert_eq!(why(&outcome), NotDeleted::ProjectUnknown(&NotDone::Taken));
    }

    /// The entry that could not be put back is said before the bin's reason.
    #[test]
    fn a_refused_target_says_whether_its_entry_is_back() {
        let no_bin = || NotDone::Failed(Failure::NoBin);
        let kept = vec![(key("/project"), NotDone::Taken)];
        assert_eq!(
            why(&stopped("/target", no_bin(), kept)),
            NotDeleted::EntryNotBack {
                why: &no_bin(),
                back: &NotDone::Taken
            }
        );
        let other_kept = vec![(key("/other"), NotDone::Taken)];
        let refused = stopped("/target", no_bin(), other_kept);
        assert_eq!(why(&refused), NotDeleted::NoBin);
        let failed = NotDone::Failed(Failure::Io("locked".into()));
        let refused = stopped("/target", failed, Vec::new());
        assert_eq!(why(&refused), NotDeleted::BinRefused("locked"));
    }

    #[test]
    fn a_removal_that_stopped_names_the_file_only_when_it_is_another() {
        let at_target = stopped("/target", NotDone::NotEmpty, Vec::new());
        let why_there = &NotDone::NotEmpty;
        assert_eq!(
            why(&at_target),
            NotDeleted::Stopped {
                other: None,
                why: why_there
            }
        );
        let at_other = stopped("/other", NotDone::NotEmpty, Vec::new());
        assert_eq!(
            why(&at_other),
            NotDeleted::Stopped {
                other: Some(&key("/other")),
                why: why_there
            }
        );
        let mut ended = OperationOutcome::unsupported();
        assert_eq!(why(&ended), NotDeleted::NoBin);
        ended.ended = EndReason::Done;
        assert_eq!(why(&ended), NotDeleted::NotRemoved);
    }
}
