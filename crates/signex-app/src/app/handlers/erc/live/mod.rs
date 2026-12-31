//! Live ERC (#1288): quiet, and opt-in through the `live_erc` preference
//! (off by default, Caner 2026-12-03, #3493). Once on, after an edit settles
//! the ERC runs in the background and the findings on the nets the edit
//! changed are replaced (`signex_erc::live`); the canvas markers and the
//! counts follow. Run ERC stays the full check. Rules: `docs/ERC_RULES.md`,
//! "Live ERC".

mod job;
mod run;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use signex_types::schematic::SchematicSheet;

pub(crate) use job::LiveErcOutcome;

use crate::app::core::project_id::ProjectId;

/// A sheet as the last live check read it; `None` when it was first seen in
/// the update that edited it, so the next check takes all its findings.
pub(crate) type Baseline = Option<Arc<SchematicSheet>>;

/// Where an edit was made: a sheet it changed and that sheet's own project
/// (#4370), whichever window showed it. The check owed to it reads this
/// project's rules, waivers, pages and root, whichever project is in view
/// when it runs. An edit of the project alone (no sheet changed) is noted
/// at the document in view.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EditedIn {
    /// `None` for a sheet of no project.
    pub project: Option<ProjectId>,
    pub sheet: Option<PathBuf>,
}

/// Live ERC's messages, under `ErcMsg::Live`.
#[derive(Debug, Clone)]
pub enum LiveErcMsg {
    /// No edit for `CoreSettings::live_erc_debounce` since the wait `token`
    /// began.
    DebounceElapsed(u64),
    /// A live check finished; applied only if `generation` is still newest.
    Finished {
        generation: u64,
        result: Arc<Result<LiveErcOutcome, String>>,
    },
    /// The `toggle_live_erc` command from a key, the palette or a menu: the
    /// preference flips.
    Toggled,
}

/// Live ERC's state in the Model.
#[derive(Debug)]
pub(crate) struct LiveErc {
    /// The `live_erc` preference; off by default (#3493).
    pub enabled: bool,
    /// False in a headless run: it draws no markers, and `check_erc` is its
    /// check.
    pub runs_here: bool,
    /// The sheet edit epoch the last observed edit left.
    seen_epoch: u64,
    /// The newest debounce wait, while one is owed.
    pending: Option<u64>,
    /// Token of the newest debounce wait.
    debounce: u64,
    /// Token of the newest live check; a stale result is dropped.
    generation: u64,
    /// A live check is in flight.
    running: bool,
    /// Each open sheet as the last applied check read it.
    pub baselines: HashMap<PathBuf, Baseline>,
    /// Each open sheet's engine revision at the last update, so an edit
    /// finds the sheets it changed.
    revisions: HashMap<PathBuf, u64>,
    /// Where the edits still owed a check were made, one entry per sheet;
    /// empty once they are checked or dropped, and for a check with no edit
    /// (a template change).
    edited_in: Vec<EditedIn>,
    /// The notes of the check out, owed again if it is dropped and waited
    /// for again.
    in_flight: Vec<EditedIn>,
}

impl LiveErc {
    /// The state at launch, with the saved preference.
    pub(crate) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            runs_here: true,
            seen_epoch: 0,
            pending: None,
            debounce: 0,
            generation: 0,
            running: false,
            baselines: HashMap::new(),
            revisions: HashMap::new(),
            edited_in: Vec::new(),
            in_flight: Vec::new(),
        }
    }

    /// Whether live checks run: the preference is on and there is a window.
    pub(crate) fn is_active(&self) -> bool {
        self.enabled && self.runs_here
    }

    /// Note the sheet edit epoch after an update: a new edit starts (or
    /// restarts) the wait. Returns whether `epoch` is a new edit.
    pub(crate) fn observe(&mut self, epoch: u64) -> bool {
        if epoch == self.seen_epoch {
            return false;
        }
        self.seen_epoch = epoch;
        if self.is_active() {
            self.debounce += 1;
            self.pending = Some(self.debounce);
        }
        true
    }

    /// The new edit [`Self::observe`] saw was made in `at`: the check owed
    /// to it reads that project, even after another one comes into view.
    /// Edits of several projects before one check are each noted.
    pub(crate) fn note_edited_in(&mut self, at: EditedIn) {
        if self.is_active() && !self.edited_in.contains(&at) {
            self.edited_in.push(at);
        }
    }

    /// Where the edits still owed a check were made; empty when none is
    /// noted.
    pub(crate) fn edited_in(&self) -> &[EditedIn] {
        &self.edited_in
    }

    /// The open sheets whose engine revision moved since the last call,
    /// given each open sheet's path and revision; the others are forgotten.
    pub(crate) fn changed_sheets(
        &mut self,
        open: impl IntoIterator<Item = (PathBuf, u64)>,
    ) -> Vec<PathBuf> {
        let before = std::mem::take(&mut self.revisions);
        let mut changed = Vec::new();
        for (path, revision) in open {
            if before.get(&path) != Some(&revision) {
                changed.push(path.clone());
            }
            self.revisions.insert(path, revision);
        }
        changed
    }

    /// The owed check is dropped unrun: the project of its edit closed.
    pub(crate) fn drop_owed_edit(&mut self) {
        self.edited_in.clear();
    }

    /// The wait the subscription times, if any.
    pub(crate) fn pending(&self) -> Option<u64> {
        self.pending
    }

    /// The wait `token` ended: true when it is still the newest one, which
    /// it then settles.
    pub(crate) fn take_elapsed(&mut self, token: u64) -> bool {
        if self.pending != Some(token) {
            return false;
        }
        self.pending = None;
        true
    }

    /// Wait again: a full run was in flight when the wait ended.
    pub(crate) fn rearm(&mut self) {
        self.debounce += 1;
        self.pending = Some(self.debounce);
    }

    /// A live check starts; its token. The notes it checks go out with it.
    pub(crate) fn begin(&mut self) -> u64 {
        self.generation += 1;
        self.running = true;
        self.in_flight = std::mem::take(&mut self.edited_in);
        self.generation
    }

    /// A full ERC run started: a live check still out is dropped. With no
    /// wait owed, nothing is owed any more, so the edits' notes go too.
    pub(crate) fn supersede(&mut self) {
        self.generation += 1;
        self.running = false;
        self.in_flight.clear();
        if self.pending.is_none() {
            self.edited_in.clear();
        }
    }

    /// Drop the check out and wait again for the same edits, their notes
    /// (the check out's too) kept.
    fn supersede_and_rearm(&mut self) {
        let mut noted = std::mem::take(&mut self.edited_in);
        for at in std::mem::take(&mut self.in_flight) {
            if !noted.contains(&at) {
                noted.push(at);
            }
        }
        self.supersede();
        self.rearm();
        self.edited_in = noted;
    }

    /// ERC was cleared (#4198): the wait still owed and a check still out
    /// are dropped, and the next check reads against the sheets as they are
    /// now, so it brings no finding of an edit made before the Clear.
    pub(crate) fn clear(&mut self) {
        self.pending = None;
        self.supersede();
        self.baselines.clear();
        self.edited_in.clear();
    }

    /// The project in view changed or a project closed (#4198): a wait or a
    /// check from before is dropped, and the edits it was for are owed a
    /// new check after a new wait, of the projects they were made in.
    pub(crate) fn restart_owed(&mut self) {
        if self.pending.is_none() && !self.running {
            self.edited_in.clear();
            return;
        }
        self.supersede_and_rearm();
    }

    /// A live check `generation` finished: true when it is the newest. Its
    /// edits are checked; with no newer edit waiting, nothing is owed.
    pub(crate) fn finish(&mut self, generation: u64) -> bool {
        if generation != self.generation {
            return false;
        }
        self.running = false;
        self.in_flight.clear();
        if self.pending.is_none() {
            self.edited_in.clear();
        }
        true
    }

    /// A live check is in flight.
    pub(crate) fn is_running(&self) -> bool {
        self.running
    }

    /// Turned off: nothing is owed and a check still out is dropped.
    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.pending = None;
            self.supersede();
            self.baselines.clear();
            self.edited_in.clear();
        }
    }

    /// The frame templates changed with no sheet edit (#3665): every open
    /// sheet is checked whole by a new check after the wait, and a check
    /// still out, read on the old templates, is dropped.
    pub(crate) fn recheck_every_sheet(&mut self) {
        if !self.is_active() {
            return;
        }
        for baseline in self.baselines.values_mut() {
            *baseline = None;
        }
        self.supersede_and_rearm();
    }
}
