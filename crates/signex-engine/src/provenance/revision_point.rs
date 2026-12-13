//! Where the state a document held at a revision sits on its undo stack
//! (#3894), for `restore_revisions`. The rule and its limits are in
//! `docs/PROVENANCE.md`, "Restoring a revision".

use super::StampedStep;

/// The state a document held at a revision, as a place on its undo stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionPoint {
    /// No applied step is newer than the revision: the document holds it now.
    Now,
    /// The state the undo step at this index restores: the one before it.
    Before(usize),
}

/// The revision is older than every step the history still keeps, and the
/// undo depth dropped the steps that reached back to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RevisionDropped;

/// The state at `revision`: the one the newest applied step at or below it
/// left, else the state before the oldest kept step. `applied` is each undo
/// step's revision, oldest first; `trimmed` says the undo depth dropped
/// older steps, so the state before the oldest kept one is not the oldest.
pub fn revision_point(
    applied: impl IntoIterator<Item = u64>,
    trimmed: bool,
    revision: u64,
) -> Result<RevisionPoint, RevisionDropped> {
    match applied.into_iter().position(|at| at > revision) {
        None => Ok(RevisionPoint::Now),
        Some(0) if trimmed => Err(RevisionDropped),
        Some(index) => Ok(RevisionPoint::Before(index)),
    }
}

/// [`revision_point`] of a stamped undo stack, oldest first.
pub fn revision_point_of<S: StampedStep>(
    steps: &[S],
    trimmed: bool,
    revision: u64,
) -> Result<RevisionPoint, RevisionDropped> {
    let applied = steps.iter().map(|step| step.stamp().applied_at());
    revision_point(applied, trimmed, revision)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_revision_names_the_state_the_newest_step_at_or_below_it_left() {
        let steps = [10, 20, 30];
        assert_eq!(revision_point(steps, false, 35), Ok(RevisionPoint::Now));
        assert_eq!(revision_point(steps, false, 30), Ok(RevisionPoint::Now));
        assert_eq!(
            revision_point(steps, false, 25),
            Ok(RevisionPoint::Before(2))
        );
        assert_eq!(
            revision_point(steps, false, 20),
            Ok(RevisionPoint::Before(2))
        );
        assert_eq!(
            revision_point(steps, false, 5),
            Ok(RevisionPoint::Before(0))
        );
    }

    #[test]
    fn a_revision_below_a_trimmed_history_is_dropped() {
        assert_eq!(revision_point([10, 20], true, 5), Err(RevisionDropped));
        assert_eq!(
            revision_point([10, 20], true, 15),
            Ok(RevisionPoint::Before(1))
        );
        let none: [u64; 0] = [];
        assert_eq!(revision_point(none, true, 5), Ok(RevisionPoint::Now));
    }
}
