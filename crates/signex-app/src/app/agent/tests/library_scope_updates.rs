//! #3580: `apply_library_updates` on the agent channel checks the scope of
//! the parts the request updates, not of every part waiting beside them.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_library::RowId;
use uuid::Uuid;

use super::call_settled;
use super::library_scope::{RULE, doc, two_projects};
use crate::app::Signex;
use crate::library::updates_dialog::{BumpKind, LibraryUpdateEntry, LibraryUpdatesState};

pub(super) fn waiting_entry(designator: &str, library_id: Uuid) -> LibraryUpdateEntry {
    LibraryUpdateEntry {
        symbol_uuid: Uuid::now_v7(),
        ref_des: designator.to_string(),
        internal_pn: format!("PN-{designator}"),
        lib_id: format!("{library_id}:{}", Uuid::now_v7()),
        library_id,
        library_name: "Lib".to_string(),
        row_id: RowId::from_uuid(Uuid::now_v7()),
        library_path: PathBuf::from("/nowhere/lib.snxlib"),
        current_version: "1.0.0".to_string(),
        latest_version: "1.0.1".to_string(),
        bump_kind: BumpKind::Patch,
        selected: false,
        conflicts: Vec::new(),
    }
}

/// Sheet `a` of project A with U1 (library A) and U7 (library B) waiting.
fn waiting(app: &mut Signex, dir: &Path, library_a: Uuid, library_b: Uuid) {
    let sheet = dir.join("a.snxsch");
    let mut state = LibraryUpdatesState::new(
        sheet.clone(),
        vec![
            waiting_entry("U1", library_a),
            waiting_entry("U7", library_b),
        ],
    );
    state.engine_instance = app
        .document_state
        .engines
        .get(&sheet)
        .map_or(0, signex_engine::Engine::instance_id);
    app.library.library_updates = Some(state);
}

/// U1 (the project's library) is updated while U7 (another project's) is left
/// waiting; a request that updates U7 is refused with the rule and leaves
/// both waiting.
#[test]
fn only_the_parts_the_request_updates_are_checked_for_scope() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, id_b) = two_projects(a.path(), b.path());
    waiting(&mut app, a.path(), id_a, id_b);
    let ticks = |app: &Signex| -> Vec<(String, bool)> {
        let state = app.library.library_updates.as_ref().expect("waiting");
        let mut ticks: Vec<_> = state
            .entries
            .iter()
            .map(|entry| (entry.ref_des.clone(), entry.selected))
            .collect();
        ticks.sort();
        ticks
    };
    let started = ticks(&app);

    let refused = call_settled(
        &mut app,
        "apply_library_updates",
        json!({"document": doc(a.path()), "designators": "U7"}),
    );
    assert_eq!(refused["status"], "refused", "{refused}");
    assert!(refused.to_string().contains(RULE), "{refused}");
    let still = app.library.library_updates.as_ref().expect("still waiting");
    assert_eq!(still.entries.len(), 2, "the dialog is as it was");
    assert_eq!(ticks(&app), started, "the ticks are as they were");

    let reply = call_settled(
        &mut app,
        "apply_library_updates",
        json!({"document": doc(a.path()), "designators": "U1"}),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    let updating = reply["data"]["updating"].as_array().expect("updating");
    assert_eq!(updating.len(), 1, "{reply}");
    assert_eq!(updating[0]["designator"], "U1", "{reply}");
    assert_eq!(reply["data"]["kept"], json!(["U7"]), "{reply}");
}
