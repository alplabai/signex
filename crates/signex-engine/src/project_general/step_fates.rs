//! Finding a recorded step again after undos and redos (#3715): whether it
//! is applied now. A step on the undo stack is applied, one on the redo
//! stack is not. A step that left both stacks is not guessed from counts:
//! the history records each one as it goes, either cut (its redo branch cut
//! by a new edit, or dropped by a lower depth: undone for good) or evicted
//! (pushed off the bottom of the undo stack by the depth cap: still
//! applied).

use crate::provenance::{StepMark, step_mark};

use super::{GeneralStep, ProjectGeneralHistory};

/// One recorded step: the marks taken before and after the edit that
/// recorded it. Only that step of its history was recorded between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeneralStepRef {
    from: StepMark,
    to: StepMark,
}

/// The steps that left both stacks, by their recording order
/// (`StepStamp::seq`).
#[derive(Debug, Clone, Default)]
pub(super) struct StepFates {
    /// The steps cut, as `(first, last)` ranges, sorted, never overlapping.
    /// Steps cut at once are the end of the timeline, newer than every step
    /// still applied, so one range covers them all.
    cut: Vec<(u64, u64)>,
    /// The newest step the depth cap evicted; the cap evicts oldest first.
    evicted_up_to: u64,
}

impl StepFates {
    fn note_cut(&mut self, first: u64, last: u64) {
        self.cut.push((first, last));
        self.cut.sort_unstable();
        let mut merged: Vec<(u64, u64)> = Vec::with_capacity(self.cut.len());
        for (first, last) in self.cut.drain(..) {
            match merged.last_mut() {
                Some(held) if first <= held.1 => held.1 = held.1.max(last),
                _ => merged.push((first, last)),
            }
        }
        self.cut = merged;
    }

    /// Whether a step recorded after `from` and up to `to` was cut.
    fn cut_between(&self, from: u64, to: u64) -> bool {
        self.cut
            .iter()
            .any(|&(first, last)| first <= to && last > from)
    }
}

/// The recording order of every step on the undo and the redo stack.
pub(super) struct StackSeqs {
    undo: Vec<u64>,
    redo: Vec<u64>,
}

impl ProjectGeneralHistory {
    /// The step an edit made since `from` (a [`step_mark`] taken before it)
    /// recorded, as a reference; `None` when it recorded none.
    pub fn step_since(&self, from: StepMark) -> Option<GeneralStepRef> {
        let newest = self.history.undo_steps().last()?;
        newest.stamp.is_after(from).then(|| GeneralStepRef {
            from,
            to: step_mark(),
        })
    }

    /// Whether `step` is applied now: on the undo stack, or evicted by the
    /// depth cap. On the redo stack, or cut, it is not; nor, on the safe
    /// side, is a step the history has no record of.
    pub fn is_applied(&self, step: GeneralStepRef) -> bool {
        let (from, to) = (step.from.seq(), step.to.seq());
        let within = |seq: u64| seq > from && seq <= to;
        let seqs = self.stack_seqs();
        if seqs.undo.iter().any(|&seq| within(seq)) {
            return true;
        }
        if seqs.redo.iter().any(|&seq| within(seq)) || self.fates.cut_between(from, to) {
            return false;
        }
        self.fates.evicted_up_to > from
    }

    /// Record `step` on the undo stack, noting the redo branch it cuts and
    /// a step the cap evicts.
    pub(super) fn record_step(&mut self, step: GeneralStep) {
        let before = self.stack_seqs();
        self.history.record(step);
        self.note_fates(before);
    }

    /// The recording order of the steps on both stacks now.
    pub(super) fn stack_seqs(&self) -> StackSeqs {
        let seqs = |steps: &[GeneralStep]| -> Vec<u64> {
            steps.iter().map(|step| step.stamp.seq()).collect()
        };
        StackSeqs {
            undo: seqs(self.history.undo_steps()),
            redo: seqs(self.history.redo_steps()),
        }
    }

    /// Record the fate of every step that was on a stack in `before` and is
    /// on neither now: off the undo stack, evicted; off the redo stack, cut.
    pub(super) fn note_fates(&mut self, before: StackSeqs) {
        let now = self.stack_seqs();
        let gone = |seq: &u64| !now.undo.contains(seq) && !now.redo.contains(seq);
        if let Some(evicted) = before.undo.iter().copied().filter(gone).max() {
            self.fates.evicted_up_to = self.fates.evicted_up_to.max(evicted);
        }
        let cut: Vec<u64> = before.redo.iter().copied().filter(gone).collect();
        if let (Some(first), Some(last)) = (cut.iter().min(), cut.iter().max()) {
            self.fates.note_cut(*first, *last);
        }
    }
}
