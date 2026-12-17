//! The footprint sketch solve's bookkeeping: what is owed, in flight and
//! unsettled (#1047). Owed work of the draft, so UI-free: listed as a UI-free
//! module in `scripts/uifree-state.txt` (#3314). The solve itself, its `Task`
//! and its messages stay in `library/editor/footprint/sketch_solve_task.rs`,
//! which re-exports these types at their old paths.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use signex_history::SavePoint;
use signex_sketch::SketchData;
use uuid::Uuid;

use crate::app::footprint_history::FootprintHistorySnapshot;

/// The desktop clock the editor's solver reads its LM time from: the solver
/// reads no clock itself (#2431). Monotonic, since the first call.
pub(crate) fn host_clock() -> Duration {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed()
}

/// What a drag batch has to settle, anchored to where the batch began: the
/// undo history as it stood (`history_len_before` steps, the last of them
/// the last solved state) and the sketch at that moment. Nothing here counts
/// ticks, so a tick that records no step, or an extra one, cannot skew it.
#[derive(Debug, Clone)]
pub(crate) struct UnsolvedEdits {
    pub(crate) revert_to: Option<SketchData>,
    /// The first tick's undo step: the last solved state before the drag.
    /// When the batch is accepted, its steps collapse to this one.
    pub(crate) first_step: Option<FootprintHistorySnapshot>,
    /// `history.len()` before the first tick: how many undo steps predate
    /// the drag.
    pub(crate) history_len_before: usize,
    /// How many steps fell off the bottom of a full history while the batch
    /// ran. The pre-drag steps still present are the first
    /// `history_len_before - evictions`.
    pub(crate) evictions: usize,
    pub(crate) dirty_before: Option<bool>,
    /// The save point before the first tick, given back with the flag.
    pub(crate) point_before: Option<SavePoint>,
    /// The redo stack the first tick would have cleared, parked here so a
    /// rejection can give it back.
    pub(crate) redo_before: Option<Vec<FootprintHistorySnapshot>>,
    /// The pre-drag steps that fell off, oldest first. Evicted steps of the
    /// drag itself are not kept.
    pub(crate) evicted: Vec<FootprintHistorySnapshot>,
}

/// What one settled message left behind while a drag batch was pending.
pub(crate) struct SettledTick {
    pub(crate) dirty_before: bool,
    pub(crate) point_before: SavePoint,
    /// The message moved the sketch and owes a solve (as opposed to a drag
    /// tick that changed nothing).
    pub(crate) deferred: bool,
    pub(crate) kept: bool,
    pub(crate) history_len: usize,
    pub(crate) evicted: Option<FootprintHistorySnapshot>,
    /// The step this tick recorded, when it is the batch's first.
    pub(crate) step: Option<FootprintHistorySnapshot>,
    pub(crate) redo: Vec<FootprintHistorySnapshot>,
}

/// Per-editor bookkeeping for the off-thread solve. Lives in the editor
/// state, so it is per tab and gone with the tab.
#[derive(Debug, Clone)]
pub struct SketchSolveSlot {
    /// Unique per editor state: an answer for another instance (an editor
    /// that was closed and reopened, or whose state was rebuilt by a
    /// footprint switch) is never applied, whatever its generation.
    instance: Uuid,
    /// Bumped by every edit that moves geometry, every inline solve and
    /// every undo/redo. A result is applied only if its generation is
    /// still this one.
    generation: u64,
    /// The generation of the solve running off-thread, if one is. At most
    /// one runs at a time; a superseded one stays here until it answers.
    in_flight: Option<u64>,
    /// An edit is waiting for a solve that has not started.
    wanted: bool,
    unsolved: Option<UnsolvedEdits>,
    /// The next solve re-solves a sketch a rejection just put back, so it
    /// must not wipe the rejection's warning.
    after_revert: bool,
    /// The last solve left the redundancy pass out (#1685); it is waiting
    /// for `sketch_redundancy_task::dispatch_redundancy`.
    redundancy_owed: bool,
    /// A redundancy pass is running off-thread. At most one at a time.
    redundancy_running: bool,
    /// The footprint was just opened and its display solve has not been
    /// started (#2468).
    open_solve_owed: bool,
}

impl Default for SketchSolveSlot {
    fn default() -> Self {
        Self {
            instance: Uuid::now_v7(),
            generation: 0,
            in_flight: None,
            wanted: false,
            unsolved: None,
            after_revert: false,
            redundancy_owed: false,
            redundancy_running: false,
            open_solve_owed: false,
        }
    }
}

impl SketchSolveSlot {
    pub fn instance(&self) -> Uuid {
        self.instance
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn is_redundancy_owed(&self) -> bool {
        self.redundancy_owed
    }

    pub fn is_redundancy_running(&self) -> bool {
        self.redundancy_running
    }

    /// A solve baked; it owes the pass when it left it out.
    pub(crate) fn set_redundancy_owed(&mut self, owed: bool) {
        self.redundancy_owed = owed;
    }

    pub(crate) fn clear_redundancy_owed(&mut self) {
        self.redundancy_owed = false;
    }

    pub(crate) fn start_redundancy(&mut self) {
        self.redundancy_running = true;
    }

    pub(crate) fn finish_redundancy(&mut self) {
        self.redundancy_running = false;
    }

    /// The footprint was opened: its sketch is owed a display solve.
    pub(crate) fn owe_open_solve(&mut self) {
        self.open_solve_owed = true;
    }

    /// Whether the open solve is owed, clearing it.
    pub(crate) fn take_open_solve(&mut self) -> bool {
        std::mem::take(&mut self.open_solve_owed)
    }

    pub fn is_in_flight(&self) -> bool {
        self.in_flight.is_some()
    }

    /// An edit waits for a solve and none is running: one may start.
    pub(crate) fn can_start(&self) -> bool {
        self.wanted && self.in_flight.is_none()
    }

    /// Take the wanted solve. `started` is the generation of the solve
    /// that was started for it, `None` when there was nothing to solve.
    pub(crate) fn claim(&mut self, started: Option<u64>) {
        self.wanted = false;
        if started.is_some() {
            self.in_flight = started;
        }
    }

    /// A solve is owed: an edit moved geometry that no applied result
    /// covers yet, and either no solve has started for it or the one
    /// running is for the current sketch.
    pub fn is_solve_owed(&self) -> bool {
        self.wanted || self.in_flight == Some(self.generation)
    }

    /// An edit moved geometry; the sketch needs a solve.
    pub(crate) fn note_edit(&mut self, sketch_before: &Option<SketchData>) {
        self.generation += 1;
        self.wanted = true;
        self.after_revert = false;
        if self.unsolved.is_none() {
            self.unsolved = Some(UnsolvedEdits {
                revert_to: sketch_before.clone(),
                first_step: None,
                history_len_before: 0,
                evictions: 0,
                dirty_before: None,
                point_before: None,
                redo_before: None,
                evicted: Vec::new(),
            });
        }
    }

    /// Whether the message that just ran left a drag solve owed: an edit
    /// moved geometry since `generation_before` and nothing solved it.
    pub(crate) fn tick_pending(&self, generation_before: u64) -> bool {
        self.generation != generation_before && self.unsolved.is_some()
    }

    /// Whether a drag batch is pending.
    pub(crate) fn has_unsolved(&self) -> bool {
        self.unsolved.is_some()
    }

    /// The undo steps a pending batch holds outside the history (its first
    /// step, the parked redo stack, the evicted steps), which the solve
    /// puts back: a save that lands meanwhile rewrites them with the
    /// history, or they bring back what the file moved past (#3935).
    pub(crate) fn held_steps_mut(&mut self) -> impl Iterator<Item = &mut FootprintHistorySnapshot> {
        self.unsolved.iter_mut().flat_map(|batch| {
            (batch.first_step.iter_mut())
                .chain(batch.redo_before.iter_mut().flatten())
                .chain(batch.evicted.iter_mut())
        })
    }

    /// The editor settled a message while a batch was pending: remember
    /// what it left in undo history and the dirty flag, in case the solve
    /// rejects the batch.
    pub(crate) fn note_settled(&mut self, tick: SettledTick) {
        let Some(unsolved) = self.unsolved.as_mut() else {
            return;
        };
        if tick.deferred {
            unsolved.dirty_before.get_or_insert(tick.dirty_before);
            unsolved.point_before.get_or_insert(tick.point_before);
            unsolved.redo_before.get_or_insert(tick.redo);
        }
        if !tick.kept {
            return;
        }
        if tick.deferred && unsolved.first_step.is_none() {
            // The batch's first step went on, and one fell off the bottom
            // if the history was already full.
            unsolved.first_step = tick.step;
            unsolved.history_len_before =
                (tick.history_len + usize::from(tick.evicted.is_some())).saturating_sub(1);
        }
        if let Some(evicted) = tick.evicted {
            unsolved.evictions += 1;
            // Only steps that predate the drag are worth giving back.
            if unsolved.evicted.len() < unsolved.history_len_before {
                unsolved.evicted.push(evicted);
            }
        }
    }

    /// Something other than a drag solve now owns the sketch (an inline
    /// solve, an undo, a redo): any result still in flight is stale and
    /// nothing is owed. The stale task keeps its slot until its answer
    /// arrives, so a new solve never overlaps it on the blocking pool.
    pub fn supersede(&mut self) {
        self.generation += 1;
        self.wanted = false;
        self.unsolved = None;
        self.after_revert = false;
    }

    /// Whether the next settled tick is the first of its drag batch, whose
    /// undo step is the one the batch collapses to.
    pub(crate) fn awaiting_first_step(&self) -> bool {
        self.unsolved
            .as_ref()
            .is_some_and(|u| u.first_step.is_none())
    }

    /// A rejection put the sketch back; solve it again so the canvas and
    /// the baked geometry match.
    pub(crate) fn resolve_after_revert(&mut self) {
        self.generation += 1;
        self.wanted = true;
        self.after_revert = true;
    }

    /// The solve for `generation` landed. Only the running solve frees the
    /// slot: an answer for any other generation is not the one in flight.
    pub(crate) fn finish_flight(&mut self, generation: u64) {
        if self.in_flight == Some(generation) {
            self.in_flight = None;
        }
    }

    /// Hand over what a current result settles.
    pub(crate) fn take_settled(&mut self) -> (Option<UnsolvedEdits>, bool) {
        (self.unsolved.take(), std::mem::take(&mut self.after_revert))
    }
}
