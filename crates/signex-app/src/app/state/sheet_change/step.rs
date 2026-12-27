//! A command client's undo step over one or several sheets (#2704, ADR-0006
//! command inventory row 8): open a transaction on every sheet, then land
//! them all under one new undo group or none. The sheets an edit brought in
//! (`step_joined.rs`) land and roll back with the named ones.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_engine::{DocumentPatch, Engine, UndoGroupId};

use super::notices::{engine_notice_events, take_back_error_notice};
use crate::app::core::event::{ChangeCause, CoreEvent};
use crate::app::core::origin::Origin;
use crate::app::state::DocumentState;
use crate::app::state::sheet_refs::file_label;

/// The step to land, from [`DocumentState::land_step`]'s caller.
#[derive(Debug)]
pub(crate) struct StepLanding<'a> {
    /// The sheets the call named, each with an open transaction.
    pub(crate) sheets: &'a [PathBuf],
    /// The refresh each sheet is owed; one not listed is refreshed whole.
    pub(crate) owed: HashMap<PathBuf, DocumentPatch>,
    pub(crate) label: String,
    pub(crate) origin: &'a Origin,
    /// Whether what the engines held back while the step ran is said now.
    /// `false` leaves it with the engine for that sheet's next edit.
    pub(crate) says_notices: bool,
}

/// A step that landed.
#[derive(Debug)]
#[must_use = "project the events"]
pub(crate) struct LandedStep {
    pub(crate) group: UndoGroupId,
    /// Each sheet and whether it changed; a joined sheet only when it did.
    pub(crate) sheets: Vec<(PathBuf, bool)>,
    /// Those that changed; when none did, no step was recorded.
    pub(crate) changed: Vec<PathBuf>,
    pub(crate) events: Vec<CoreEvent>,
}

/// A step that did not land: nothing of it is left on any sheet.
#[derive(Debug)]
#[must_use = "project the events"]
pub(crate) struct StepRefused {
    pub(crate) reason: String,
    /// The take-back of sheets already committed; empty after a rollback.
    pub(crate) events: Vec<CoreEvent>,
    /// A commit failed though every one of several sheets was ready.
    pub(crate) after_ready: bool,
}

impl DocumentState {
    /// A transaction on every sheet, or none: a sheet that cannot begin
    /// (read-only, busy) takes the ones begun before it back.
    pub(crate) fn begin_sheets(&mut self, sheets: &[PathBuf]) -> Result<(), String> {
        for (index, path) in sheets.iter().enumerate() {
            let begun = match self.engines.get_mut(path) {
                Some(engine) => engine.begin_transaction().map_err(|e| e.to_string()),
                None => Err(format!("{} is not loaded", path.display())),
            };
            if let Err(why) = begun {
                self.roll_back_transactions(&sheets[..index]);
                return Err(if sheets.len() > 1 {
                    format!("{}: {why}", file_label(path))
                } else {
                    why
                });
            }
        }
        Ok(())
    }

    /// The step is refused: `sheets` and every sheet that joined it go back
    /// to what they were when their transaction began.
    pub(crate) fn roll_back_sheets(&mut self, sheets: &[PathBuf]) {
        self.roll_back_transactions(sheets);
        let joined = self.take_joined();
        self.roll_back_joined(&joined);
    }

    /// Commit the named sheets and the joined ones under one new group, record
    /// the step and settle what changed; or leave nothing of it.
    pub(crate) fn land_step(&mut self, step: StepLanding<'_>) -> Result<LandedStep, StepRefused> {
        let joined = self.take_joined();
        let sheets: Vec<PathBuf> = (step.sheets.iter().cloned())
            .chain(joined.iter().map(|sheet| sheet.path.clone()))
            .collect();
        // With one sheet the commit itself refuses, and nothing has landed to
        // take back; with several, none commits until every one can.
        if sheets.len() > 1 && !self.can_commit_all(&sheets) {
            self.roll_back_transactions(&sheets);
            self.roll_back_joined(&joined);
            return Err(StepRefused {
                reason: "a sheet's transaction cannot commit".to_string(),
                events: Vec::new(),
                after_ready: false,
            });
        }
        let group = self.mint_undo_group();
        let mut landed = match self.commit_sheets(&sheets, group) {
            Ok(landed) => landed,
            Err(refused) => {
                // Taken back or rolled back already; a sheet loaded for the
                // step goes too.
                self.roll_back_joined(&joined);
                return Err(refused);
            }
        };
        let mut events = Vec::new();
        if step.says_notices {
            for (path, _) in &landed {
                if let Some(engine) = self.engines.get_mut(path) {
                    events.extend(engine_notice_events(engine));
                }
            }
        }
        let changed: Vec<PathBuf> = (landed.iter())
            .filter(|(_, changed)| *changed)
            .map(|(path, _)| path.clone())
            .collect();
        self.settle_joined(group, &changed, &joined);
        landed.retain(|(path, changed)| *changed || !joined.iter().any(|j| &j.path == path));
        if !changed.is_empty() {
            self.record_agent_step(group, step.label, step.origin);
        }
        for path in &changed {
            let owed = step.owed.get(path).copied().unwrap_or_default();
            let patch = if owed == DocumentPatch::NONE {
                DocumentPatch::FULL
            } else {
                owed
            };
            events.extend(self.settle_sheet_at(path, patch, ChangeCause::Edit));
        }
        Ok(LandedStep {
            group,
            sheets: landed,
            changed,
            events,
        })
    }

    fn can_commit_all(&self, sheets: &[PathBuf]) -> bool {
        (sheets.iter()).all(|path| (self.engines.get(path)).is_some_and(Engine::transaction_ready))
    }

    pub(super) fn roll_back_transactions(&mut self, sheets: &[PathBuf]) {
        for path in sheets {
            if let Some(engine) = self.engines.get_mut(path) {
                engine.rollback_transaction();
            }
        }
    }

    /// Commit every sheet under `group`. When one fails after others landed,
    /// those are taken back and the rest rolled back. The take-back is not an
    /// exact restore: the sheet's redo branch and any history the cap trimmed
    /// are gone and its revision moved. [`Self::land_step`] checks every
    /// engine first, so a step of several sheets does not reach it.
    pub(super) fn commit_sheets(
        &mut self,
        sheets: &[PathBuf],
        group: UndoGroupId,
    ) -> Result<Vec<(PathBuf, bool)>, StepRefused> {
        let mut landed: Vec<(PathBuf, bool)> = Vec::new();
        for (index, path) in sheets.iter().enumerate() {
            let result = match self.engines.get_mut(path) {
                Some(engine) => (engine.commit_transaction(Some(group))).map_err(|e| e.to_string()),
                None => Err(format!("{} is not loaded", path.display())),
            };
            match result {
                Ok(done) => landed.push((path.clone(), done.changed)),
                Err(reason) => {
                    let events = self.take_back_landed(&landed, group);
                    self.roll_back_transactions(&sheets[index..]);
                    return Err(StepRefused {
                        reason,
                        events,
                        after_ready: sheets.len() > 1,
                    });
                }
            }
        }
        Ok(landed)
    }

    /// Take back the entries of `group` that already landed on `landed`.
    fn take_back_landed(
        &mut self,
        landed: &[(PathBuf, bool)],
        group: UndoGroupId,
    ) -> Vec<CoreEvent> {
        let mut events = Vec::new();
        for (path, _) in landed.iter().filter(|(_, changed)| *changed) {
            let Some(discard) = self.discard_sheet_group_top(path, group) else {
                continue;
            };
            // A discard can leave a notice (typed drawing edit dropped).
            events.extend(discard.notices.into_iter().map(CoreEvent::from));
            if let Some(error) = discard.error {
                events.push(take_back_error_notice(&file_label(path), error));
            }
            // The revision moved with the take-back: dirtiness and the screen
            // follow.
            events.extend(self.settle_sheet_at(path, DocumentPatch::FULL, ChangeCause::Edit));
        }
        events
    }
}
