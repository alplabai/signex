//! Whole sheets landed as one new agent step (#3895, #3894): an older step
//! taken back on its own, or sheets put back to a revision. One group on
//! every sheet, so one Undo reverses it everywhere and `revert` takes it
//! back; all or nothing. See `docs/AGENT_EDITS.md`.

use std::path::{Path, PathBuf};

use signex_engine::{DocumentPatch, Engine, UndoGroupId};
use signex_types::schematic::SchematicSheet;

use super::group_run::{commit_all, record_served_step, rollback_all};
use crate::app::{Signex, UndoGroupKind, UndoGroupSheets};

/// The group a landing made, and each sheet with the revision it left.
pub(super) type Landed = (UndoGroupId, Vec<(PathBuf, u64)>);

/// Install every sheet of `sheets` as its path's new state, one undo step
/// under one new group labelled `label`. Nothing changes on a refusal.
pub(super) fn land_sheets(
    app: &mut Signex,
    sheets: Vec<(PathBuf, SchematicSheet)>,
    label: String,
) -> Result<Landed, String> {
    let paths: Vec<PathBuf> = sheets.iter().map(|(path, _)| path.clone()).collect();
    app.document_state.stage_sheet_replacements(sheets)?;
    let ready = paths.len() < 2
        || (paths.iter()).all(|path| {
            (app.document_state.engines.get(path)).is_some_and(Engine::transaction_ready)
        });
    if !ready {
        rollback_all(app, &paths);
        return Err("a sheet's transaction cannot commit; nothing was changed".to_string());
    }
    let group = app.mint_undo_group();
    let landed = commit_all(app, &paths, group, |engine, _, group| {
        engine.commit_transaction(Some(group))
    })
    .map_err(|why| format!("{why}; nothing was changed"))?;
    let changed: Vec<PathBuf> = (landed.into_iter())
        .filter(|(_, changed)| *changed)
        .map(|(path, _)| path)
        .collect();
    if changed.len() > 1 {
        let sheets = UndoGroupSheets {
            live: changed.clone(),
            kind: UndoGroupKind::AgentEdit,
            ..UndoGroupSheets::default()
        };
        app.set_undo_group_sheets(group, sheets);
    }
    if !changed.is_empty() {
        record_served_step(app, group, label);
    }
    for path in &changed {
        app.after_sheet_change(path, DocumentPatch::FULL);
    }
    // Undo or a restore can bring back an older embedded library symbol.
    app.library.drift.check_pending = true;
    let revisions = (changed.into_iter())
        .map(|path| {
            let revision = (app.document_state.engines.get(&path)).map_or(0, Engine::revision);
            (path, revision)
        })
        .collect();
    Ok((group, revisions))
}

/// The revision of the call's sheet at `path` as it is now, landed on or
/// not: what a take-back answers as the next edit's expected revision.
pub(super) fn revision_now(app: &Signex, path: &Path) -> u64 {
    (app.document_state.engines.get(path)).map_or(0, Engine::revision)
}
