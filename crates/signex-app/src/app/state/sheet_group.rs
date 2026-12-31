//! One step over several sheets, as a core operation of [`DocumentState`]:
//! the commands of each sheet run as one undo group, and the group lands on
//! every sheet or is put back. The caller loads a closed sheet itself, one
//! sheet at a time, and says what happened in the order it is handed back;
//! the shell half is `app/sheet_write.rs`.

use std::path::{Path, PathBuf};

use signex_engine::{Command, DocumentPatch, EngineError, UndoGroupId};

use super::DocumentState;
use super::history_restore::SheetGroupDiscard;
use super::sheet_change::SheetRun;
use crate::app::UndoGroupSheets;
use crate::app::core::event::{Notice, engine_notices};

/// What a sheet that refuses its commands does to the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OnRefusal {
    /// Every sheet changed before it is put back.
    PutAllBack,
    /// It is left as it was and the run goes on.
    LeaveSheet,
}

/// Where the runs over several sheets differ.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GroupRules {
    pub(crate) on_refusal: OnRefusal,
    /// Hand back what an engine says of its commands. Otherwise it stays
    /// with the sheet and is said at its next edit.
    pub(crate) says_notices: bool,
    /// Record the sheets that had no unsaved edits before the run.
    pub(crate) records_clean: bool,
}

/// A sheet the run changed.
#[derive(Debug)]
struct Changed {
    path: PathBuf,
    /// The run loaded the sheet.
    tabless: bool,
    clean_before: bool,
    patch: Option<DocumentPatch>,
}

/// A run in progress: the sheets it changed so far.
#[derive(Debug)]
#[must_use = "land the run or put it back"]
pub(crate) struct SheetGroupRun {
    group: UndoGroupId,
    rules: GroupRules,
    changed: Vec<Changed>,
}

impl SheetGroupRun {
    pub(crate) fn new(group: UndoGroupId, rules: GroupRules) -> Self {
        Self {
            group,
            rules,
            changed: Vec::new(),
        }
    }

    pub(crate) fn rules(&self) -> GroupRules {
        self.rules
    }

    /// No sheet changed so far.
    pub(crate) fn is_empty(&self) -> bool {
        self.changed.is_empty()
    }

    /// The sheets changed so far, in order.
    pub(crate) fn paths(&self) -> impl ExactSizeIterator<Item = &Path> {
        self.changed.iter().map(|done| done.path.as_path())
    }
}

/// A sheet put back, and what its engine said of it.
#[derive(Debug)]
pub(crate) struct PutBack {
    pub(crate) path: PathBuf,
    pub(crate) discard: SheetGroupDiscard,
}

/// What one sheet of a run did.
#[derive(Debug)]
#[must_use = "say the notices and the refusal"]
pub(crate) struct SheetRan {
    pub(crate) notices: Vec<Notice>,
    /// Whether the sheet changed, or why it refused.
    pub(crate) outcome: Result<bool, EngineError>,
    /// The sheets the refusal put back.
    pub(crate) put_back: Vec<PutBack>,
}

impl DocumentState {
    /// Run `commands` on the sheet at `path` as a step of `run`. `tabless`:
    /// the run loaded the sheet, so it is let go unless it changed.
    pub(crate) fn run_sheet_of_group(
        &mut self,
        run: &mut SheetGroupRun,
        path: &Path,
        tabless: bool,
        commands: Vec<Command>,
    ) -> SheetRan {
        let clean_before = !self.is_document_dirty(path);
        let mut ran = SheetRan {
            notices: Vec::new(),
            outcome: Ok(false),
            put_back: Vec::new(),
        };
        let Some(engine) = self.engines.get_mut(path) else {
            return ran;
        };
        let result = engine.execute_batch_grouped(commands, Some(run.group));
        if run.rules.says_notices {
            ran.notices = engine_notices(engine);
        }
        match result {
            Ok(result) if result.changed => {
                run.changed.push(Changed {
                    path: path.to_path_buf(),
                    tabless,
                    clean_before,
                    patch: result.patch_pair.map(|pair| pair.document),
                });
                ran.outcome = Ok(true);
                return ran;
            }
            Ok(_) => {}
            Err(error) => ran.outcome = Err(error),
        }
        if tabless {
            self.abandon_parked_sheet(path);
        }
        if ran.outcome.is_err() && run.rules.on_refusal == OnRefusal::PutAllBack {
            let changed = std::mem::take(&mut run.changed);
            ran.put_back = self.put_back_changed(run.group, changed);
        }
        ran
    }

    /// Put back every sheet `run` changed, with nothing left to redo, and
    /// let go of the sheets it loaded.
    #[must_use = "say what the sheets said"]
    pub(crate) fn put_sheet_group_back(&mut self, run: SheetGroupRun) -> Vec<PutBack> {
        self.put_back_changed(run.group, run.changed)
    }

    fn put_back_changed(&mut self, group: UndoGroupId, changed: Vec<Changed>) -> Vec<PutBack> {
        changed
            .into_iter()
            .map(|done| {
                let discard = self.discard_sheet_group_top(&done.path, group);
                if done.tabless {
                    self.abandon_parked_sheet(&done.path);
                }
                PutBack {
                    path: done.path,
                    discard: discard.unwrap_or_default(),
                }
            })
            .collect()
    }

    /// End `run` for the edit tail: the patch of `in_view`, the sheet the
    /// caller names as the one in view, and the other sheets with the group's
    /// record. `recorded` names the kind of the group and its boards;
    /// `notes_edit` as in [`SheetRun`].
    pub(crate) fn end_sheet_group(
        &self,
        in_view: Option<&Path>,
        run: SheetGroupRun,
        mut recorded: UndoGroupSheets,
        notes_edit: bool,
    ) -> (Option<DocumentPatch>, SheetRun) {
        let (mut active_patch, mut members) = (None, Vec::new());
        for done in run.changed {
            if done.tabless {
                recorded.parked.push(done.path.clone());
            }
            if run.rules.records_clean && done.clean_before {
                recorded.clean_before.push(done.path.clone());
            }
            if in_view == Some(done.path.as_path()) {
                active_patch = done.patch;
            } else {
                let patch = done.patch.unwrap_or(DocumentPatch::FULL);
                members.push((done.path.clone(), patch));
            }
            recorded.live.push(done.path);
        }
        let ended = SheetRun {
            group: run.group,
            recorded,
            members,
            notes_edit,
        };
        (active_patch, ended)
    }
}
