//! Whole sheets landed as one new agent step (#3895, #3894): an older step
//! taken back on its own, or sheets put back to a revision. One group on
//! every sheet, so one Undo reverses it everywhere and `revert` takes it
//! back; all or nothing. See `docs/AGENT_EDITS.md`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_engine::{Engine, UndoGroupId};
use signex_types::schematic::SchematicSheet;

use crate::app::Signex;
use crate::app::projector::RefreshScope;
use crate::app::state::sheet_change::StepLanding;

/// The group a landing made, and each sheet with the revision it left.
pub(super) type Landed = (UndoGroupId, Vec<(PathBuf, u64)>);

/// Record `group` as the agent's step labelled `label`, made under the
/// origin the call is served for: `revert` can take it back, and Messages
/// names it.
pub(super) fn record_served_step(app: &mut Signex, group: UndoGroupId, label: String) {
    (app.document_state).record_agent_step(group, label, &app.agent.origin);
}

/// Install every sheet of `sheets` as its path's new state, one undo step
/// under one new group labelled `label`. Nothing changes on a refusal.
pub(super) fn land_sheets(
    app: &mut Signex,
    sheets: Vec<(PathBuf, SchematicSheet)>,
    label: String,
) -> Result<Landed, String> {
    let paths: Vec<PathBuf> = sheets.iter().map(|(path, _)| path.clone()).collect();
    app.document_state.stage_sheet_replacements(sheets)?;
    let landed = app.document_state.land_step(StepLanding {
        sheets: &paths,
        owed: HashMap::new(),
        // As before #2704: what an engine says of an installed sheet comes
        // with that sheet's next edit.
        says_notices: false,
    });
    let landed = match landed {
        Ok(landed) => landed,
        Err(refused) => {
            app.project_events(refused.events, RefreshScope::Sheet);
            return Err(format!("{}; nothing was changed", refused.reason));
        }
    };
    if !landed.changed.is_empty() {
        record_served_step(app, landed.group, label);
    }
    app.project_events(landed.events, RefreshScope::Sheet);
    // Undo or a restore can bring back an older embedded library symbol.
    app.library.drift.check_pending = true;
    let revisions = (landed.changed.into_iter())
        .map(|path| {
            let revision = revision_now(app, &path);
            (path, revision)
        })
        .collect();
    Ok((landed.group, revisions))
}

/// The revision of the call's sheet at `path` as it is now, landed on or
/// not: what a take-back answers as the next edit's expected revision.
pub(super) fn revision_now(app: &Signex, path: &Path) -> u64 {
    (app.document_state.engines.get(path)).map_or(0, Engine::revision)
}
