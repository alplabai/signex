//! Whole sheets landed as one new agent step (#3895, #3894): an older step
//! taken back on its own, or sheets put back to a revision. One group on
//! every sheet, so one Undo reverses it everywhere and `revert` takes it
//! back; all or nothing. See `docs/AGENT_EDITS.md`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_engine::{Engine, UndoGroupId};
use signex_types::schematic::SchematicSheet;

use crate::app::Signex;
use crate::app::core::origin::Origin;
use crate::app::projector::RefreshScope;
use crate::app::state::DocumentState;
use crate::app::state::sheet_change::StepLanding;

/// The group a landing made, and each sheet with the revision it left.
pub(super) type Landed = (UndoGroupId, Vec<(PathBuf, u64)>);

/// Run `land` with the origin of the request being served, which the step it
/// lands is recorded with. The one ambient read of the landings: a handler
/// is not given its origin yet (ADR-0008 D3).
pub(super) fn land_as_served<T>(
    app: &mut Signex,
    land: impl FnOnce(&mut DocumentState, &Origin) -> T,
) -> T {
    land(&mut app.document_state, &app.agent.origin)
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
    let landed = land_as_served(app, |state, origin| {
        state.land_step(StepLanding {
            sheets: &paths,
            owed: HashMap::new(),
            label,
            origin,
            // As before #2704: what an engine says of an installed sheet
            // comes with that sheet's next edit.
            says_notices: false,
        })
    });
    let landed = match landed {
        Ok(landed) => landed,
        Err(refused) => {
            app.project_events(refused.events, RefreshScope::Sheet);
            return Err(format!("{}; nothing was changed", refused.reason));
        }
    };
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
