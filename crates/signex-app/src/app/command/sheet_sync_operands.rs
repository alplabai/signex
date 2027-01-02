//! How `sync_sheet_entries direction=to_sheet` writes its child sheet
//! (#1276, #2501). The core plans the change (`state/commands/sheet_sync.rs`);
//! the call does not name the child, so the run of its plan asks for the
//! parent first and then brings the child in. Nothing is written to disk.
//! Rules and refusals: `docs/CLI.md`, "Bottom-up hierarchy".

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde_json::Value;
use signex_types::schematic::SchematicSheet;

use crate::app::core::call_context::CallIds;
use crate::app::sheet_write::{SheetWrite, SheetWriteRefusal};
use crate::app::state::commands::ChildPortsPlan;
use crate::app::{Signex, UndoGroupKind};

/// Why the grouped write to the child sheet changed nothing.
fn write_refusal(refusal: SheetWriteRefusal) -> String {
    match refusal {
        SheetWriteRefusal::Busy(path) => format!("{} is being saved or moved", path.display()),
        SheetWriteRefusal::ReadOnly(path) => format!("{} opens read-only", path.display()),
        SheetWriteRefusal::NotLoaded(path) => format!("{} could not be loaded", path.display()),
        SheetWriteRefusal::NotChanged(path) => format!("{} refused the change", path.display()),
    }
}

/// Change the ports of the child of `plan`, left unsaved (a closed child goes
/// to a tabless engine from the copy read for this edit), and answer the plan.
/// New ports take their ids from `ids`.
///
/// On its own, one undo step of the child; inside an edit list the child joins
/// the list's step, so one undo reverts the parent and the child.
pub(super) fn write_child_ports(
    app: &mut Signex,
    plan: ChildPortsPlan,
    ids: &CallIds,
) -> Result<Value, String> {
    let engines = &app.document_state.engines;
    if (engines.get(&plan.parent)).is_some_and(|engine| engine.in_transaction()) {
        return write_in_agent_step(app, plan, ids);
    }
    let ChildPortsPlan {
        child,
        read,
        symbol,
        changes,
        answer,
        ..
    } = plan;
    let loaded: HashMap<PathBuf, SchematicSheet> = if engines.contains_key(&child) {
        HashMap::new()
    } else {
        HashMap::from([(child.clone(), *read)])
    };
    let write = SheetWrite {
        label: "sync_sheet_entries",
        outcome: "synced",
        kind: UndoGroupKind::SheetEntrySync,
        loaded: &loaded,
    };
    app.write_sheets_as_group(&write, BTreeMap::from([(child, ())]), |document, _| {
        signex_engine::port_sync_commands(document, &symbol, &changes, &mut &*ids)
    })
    .map_err(write_refusal)?;
    Ok(answer)
}

/// Inside an edit list: the child joins the step (`join_agent_step`, the
/// grouped write's checks) and the port changes go into its transaction,
/// committed or rolled back with the step's other sheets. A transaction that
/// is not an agent step's keeps the refusal: nothing would commit the child.
fn write_in_agent_step(
    app: &mut Signex,
    plan: ChildPortsPlan,
    ids: &CallIds,
) -> Result<Value, String> {
    if app.document_state.agent_edits.target.is_none() {
        return Err(
            "direction=to_sheet edits the child sheet, which this edit's undo step does not cover; run it as a command of its own"
                .to_string(),
        );
    }
    let path = app.join_agent_step("sync_sheet_entries", &plan.child, Some(&plan.read))?;
    let Some(engine) = app.document_state.engines.get_mut(&path) else {
        return Err(format!("{} could not be loaded", path.display()));
    };
    let batch = signex_engine::port_sync_commands(
        engine.document(),
        &plan.symbol,
        &plan.changes,
        &mut &*ids,
    );
    // An error leaves the child's transaction failed: the step rolls back.
    engine
        .execute_batch(batch)
        .map_err(|error| format!("{} refused the change: {error}", path.display()))?;
    Ok(plan.answer)
}
