//! Edits written into several sheets of a project as ONE undo group in ONE
//! `update`: Number Schematic Sheets and Back Annotate. The group itself is
//! the core's (`state/sheet_group.rs`); `run_group_sheet`, `put_group_back`
//! and `land_group` are its shell half, shared by every run over sheets.
//!
//! Data-loss rules (the project Replace's, `handlers/find_replace`):
//! - a sheet no engine holds is loaded into a tabless engine from the copy
//!   the caller read, and left unsaved; nothing is written to disk;
//! - every check runs before the first change, so a refusal changes nothing;
//!   a sheet being saved or moved, or a read-only one, refuses the whole run;
//! - a failure part-way puts every sheet back.
//!
//! The caller checks staleness and, for a closed sheet, that its file is
//! still what the copy was read from, before calling.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use signex_engine::Command;
use signex_types::schematic::SchematicSheet;

use crate::app::projector::log_notices;
use crate::app::state::sheet_group::{GroupRules, OnRefusal, PutBack, SheetGroupRun};
use crate::app::{Signex, UndoGroupKind, UndoGroupSheets};
use crate::library::closed_sheets::FileStamp;

/// Why a grouped write changed nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SheetWriteRefusal {
    /// A sheet that is not open is being saved, renamed or moved.
    Busy(PathBuf),
    /// A sheet was written by a newer Signex and opens read-only.
    ReadOnly(PathBuf),
    /// A sheet that is not open could not be loaded.
    NotLoaded(PathBuf),
    /// A sheet refused the change.
    NotChanged(PathBuf),
}

/// One grouped write: its log label, its undo wording and the copies of the
/// sheets no engine held when the caller read them, by listed path.
pub(crate) struct SheetWrite<'a> {
    pub label: &'a str,
    /// What a sheet being saved or moved "could not be", for its refusal.
    pub outcome: &'a str,
    pub kind: UndoGroupKind,
    pub loaded: &'a HashMap<PathBuf, SchematicSheet>,
}

/// A sheet of a run refused its commands; Messages says why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SheetRefused {
    /// The sheets changed before it that were put back.
    pub(crate) put_back: usize,
}

const WRITE_RULES: GroupRules = GroupRules {
    on_refusal: OnRefusal::PutAllBack,
    says_notices: false,
    records_clean: true,
};

impl Signex {
    /// Run, per sheet of `edits` (by listed path), the commands `commands`
    /// builds from the sheet's live document, all as one undo group. The
    /// number of sheets changed, or why nothing was.
    pub(crate) fn write_sheets_as_group<T>(
        &mut self,
        write: &SheetWrite<'_>,
        edits: BTreeMap<PathBuf, T>,
        commands: impl Fn(&SchematicSheet, &T) -> Vec<Command>,
    ) -> Result<usize, SheetWriteRefusal> {
        write_sheets_as_group(self, write, edits, commands)
    }

    /// [`Self::write_sheets_as_group`] under `group`, a group the caller
    /// minted for a run that also steps a board (#4146). A refusal leaves no
    /// sheet entry of `group`.
    pub(crate) fn write_sheets_in_group<T>(
        &mut self,
        write: &SheetWrite<'_>,
        group: signex_engine::UndoGroupId,
        edits: BTreeMap<PathBuf, T>,
        commands: impl Fn(&SchematicSheet, &T) -> Vec<Command>,
    ) -> Result<usize, SheetWriteRefusal> {
        write_sheets_in_group(self, write, group, edits, commands)
    }

    fn write_sheets<T>(
        &mut self,
        write: &SheetWrite<'_>,
        group: Option<signex_engine::UndoGroupId>,
        edits: BTreeMap<PathBuf, T>,
        commands: impl Fn(&SchematicSheet, &T) -> Vec<Command>,
    ) -> Result<usize, SheetWriteRefusal> {
        let mut targets = Vec::with_capacity(edits.len());
        for (listed, edit) in edits {
            let path = self.resolve_held_spelling(listed.clone());
            let tabless = !self.document_state.engines.contains_key(&path);
            if tabless
                && (self.document_state.document_saves.is_saving(&path)
                    || self.refuse_while_path_op(&path, write.outcome).is_err())
            {
                return Err(SheetWriteRefusal::Busy(path));
            }
            // An open sheet's live document, else the copy a closed one will
            // be loaded from: either way the engine would refuse the edit.
            let read_only = match self.document_state.engines.get(&path) {
                Some(engine) => engine.document().is_read_only(),
                None => write
                    .loaded
                    .get(&listed)
                    .is_some_and(SchematicSheet::is_read_only),
            };
            if read_only {
                return Err(SheetWriteRefusal::ReadOnly(path));
            }
            // An extension's lease hook (#3076): its reason is in Messages.
            if self
                .refuse_if_leased(&path, crate::extension::EditKind::Edit)
                .is_some()
            {
                return Err(SheetWriteRefusal::NotChanged(path));
            }
            targets.push((listed, path, tabless, edit));
        }
        let group = group.unwrap_or_else(|| self.mint_undo_group());
        let mut run = SheetGroupRun::new(group, WRITE_RULES);
        for (listed, path, tabless, edit) in targets {
            if tabless
                && !self.install_tabless_engine(write.label, &path, write.loaded.get(&listed))
            {
                self.put_group_back(run, write.label);
                return Err(SheetWriteRefusal::NotLoaded(path));
            }
            let Some(engine) = self.document_state.engines.get(&path) else {
                continue;
            };
            let batch = commands(engine.document(), &edit);
            let ran = self.run_group_sheet(&mut run, write.label, &path, tabless, batch);
            if ran.is_err() {
                return Err(SheetWriteRefusal::NotChanged(path));
            }
        }
        let count = run.paths().len();
        let recorded = UndoGroupSheets {
            kind: write.kind,
            ..Default::default()
        };
        self.land_group(run, recorded, false);
        self.refresh_panel_ctx();
        Ok(count)
    }

    /// Run `commands` on one sheet of `run` and say in Messages, under
    /// `label`, what the engines said and why the sheet refused. Whether the
    /// sheet changed. `tabless`: the run loaded the sheet.
    pub(crate) fn run_group_sheet(
        &mut self,
        run: &mut SheetGroupRun,
        label: &str,
        path: &Path,
        tabless: bool,
        commands: Vec<Command>,
    ) -> Result<bool, SheetRefused> {
        let ran = self
            .document_state
            .run_sheet_of_group(run, path, tabless, commands);
        log_notices(&self.ui_state.i18n, &ran.notices);
        let error = match ran.outcome {
            Ok(changed) => return Ok(changed),
            Err(error) => anyhow::Error::new(error),
        };
        let shown = path.display();
        let line = match run.rules().on_refusal {
            OnRefusal::PutAllBack => format!("{label} failed on '{shown}'"),
            OnRefusal::LeaveSheet => format!("{label}: '{shown}' was not updated"),
        };
        crate::diagnostics::log_error(&line, &error);
        let put_back = ran.put_back.len();
        say_put_back(&self.ui_state.i18n, label, ran.put_back);
        Err(SheetRefused { put_back })
    }

    /// Put back every sheet `run` changed, and let go of those it loaded.
    pub(crate) fn put_group_back(&mut self, run: SheetGroupRun, label: &str) {
        let put_back = self.document_state.put_sheet_group_back(run);
        say_put_back(&self.ui_state.i18n, label, put_back);
    }

    fn say_put_back(&self, label: &str, put_back: Vec<PutBack>) {
        for PutBack { path, discard } in put_back {
            log_notices(&self.ui_state.i18n, &discard.notices);
            if let Some(error) = discard.error {
                crate::diagnostics::log_error(
                    &format!("{label}: could not put back '{}'", path.display()),
                    &anyhow::Error::new(error),
                );
            }
        }
    }

    /// Every sheet of `run` is done: the changed ones read unsaved and are
    /// redrawn, and the group is recorded as `recorded` names it. `notes_edit`
    /// as in `SheetRun`.
    pub(crate) fn land_group(
        &mut self,
        run: SheetGroupRun,
        recorded: UndoGroupSheets,
        notes_edit: bool,
    ) {
        let docs = &self.document_state;
        let (active, run) = docs.end_sheet_group(run, recorded, notes_edit);
        self.finish_schematic_mutation(active, Some(run), true, true);
    }
}

fn say_put_back(i18n: &signex_i18n::I18n, label: &str, put_back: Vec<PutBack>) {
    for PutBack { path, discard } in put_back {
        log_notices(i18n, &discard.notices);
        if let Some(error) = discard.error {
            crate::diagnostics::log_error(
                &format!("{label}: could not put back '{}'", path.display()),
                &anyhow::Error::new(error),
            );
        }
    }
}

fn write_sheets_as_group<T>(
    app: &mut Signex,
    write: &SheetWrite<'_>,
    edits: BTreeMap<PathBuf, T>,
    commands: impl Fn(&SchematicSheet, &T) -> Vec<Command>,
) -> Result<usize, SheetWriteRefusal> {
    app.write_sheets(write, None, edits, commands)
}

fn write_sheets_in_group<T>(
    app: &mut Signex,
    write: &SheetWrite<'_>,
    group: signex_engine::UndoGroupId,
    edits: BTreeMap<PathBuf, T>,
    commands: impl Fn(&SchematicSheet, &T) -> Vec<Command>,
) -> Result<usize, SheetWriteRefusal> {
    app.write_sheets(write, Some(group), edits, commands)
}

/// The files of `stamps` that differ now from their stamp at read time; a
/// file that could not be stated then counts as changed. Blocking.
pub(crate) fn disk_changed(stamps: &[(PathBuf, Option<FileStamp>)]) -> Vec<PathBuf> {
    stamps
        .iter()
        .filter(|(path, then)| then.is_none() || FileStamp::of(path) != *then)
        .map(|(path, _)| path.clone())
        .collect()
}

#[cfg(test)]
mod tests;
