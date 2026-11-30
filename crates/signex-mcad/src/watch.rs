//! Progress and cancel for the long operations (#2498): building a board
//! body and writing a STEP file of it can take seconds on a dense board.
//! The caller passes a [`BuildWatch`]; the operation tells it how far it
//! has got between kernel calls and stops with [`McadError::Cancelled`]
//! once it asks to stop. A single kernel call is never interrupted.

use crate::error::McadError;

/// The part of the work a [`BuildWatch`] is told about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildStage {
    /// The board body: its outline, holes and cut-outs.
    Body,
    /// The STEP file: one step per face of the solids.
    StepFaces,
}

/// Watches a long operation: hears its progress and may stop it.
pub trait BuildWatch {
    /// `done` of `total` steps of `stage` are finished.
    fn progressed(&mut self, stage: BuildStage, done: usize, total: usize);

    /// Whether the caller wants the operation stopped.
    fn is_cancelled(&self) -> bool;
}

/// A watch that hears nothing and never stops the work.
#[derive(Debug, Clone, Copy, Default)]
pub struct Unwatched;

impl BuildWatch for Unwatched {
    fn progressed(&mut self, _stage: BuildStage, _done: usize, _total: usize) {}

    fn is_cancelled(&self) -> bool {
        false
    }
}

/// Reports `done` of `total` and stops with [`McadError::Cancelled`] when
/// the watch asks to.
pub(crate) fn checkpoint(
    watch: &mut dyn BuildWatch,
    operation: &'static str,
    stage: BuildStage,
    done: usize,
    total: usize,
) -> Result<(), McadError> {
    if watch.is_cancelled() {
        return Err(McadError::Cancelled { operation });
    }
    watch.progressed(stage, done.min(total), total);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Stopping(bool);

    impl BuildWatch for Stopping {
        fn progressed(&mut self, _stage: BuildStage, _done: usize, _total: usize) {}
        fn is_cancelled(&self) -> bool {
            self.0
        }
    }

    #[test]
    fn a_cancelled_watch_stops_at_the_next_checkpoint() {
        let mut going = Stopping(false);
        assert!(checkpoint(&mut going, "t", BuildStage::Body, 1, 2).is_ok());
        let mut stopped = Stopping(true);
        assert_eq!(
            checkpoint(&mut stopped, "t", BuildStage::Body, 1, 2),
            Err(McadError::Cancelled { operation: "t" })
        );
    }
}
