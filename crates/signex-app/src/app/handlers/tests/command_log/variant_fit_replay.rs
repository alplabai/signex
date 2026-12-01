//! #3137: `toggle_part_fit` acts on the selection, so its row records the
//! parts it toggled; Replay refuses it (it is not on the safe list) and so
//! never acts on whatever is selected when the replay runs.

use signex_types::project::PlacedPart;
use signex_types::schematic::{SchematicSheet, Symbol};

use super::*;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};

/// A project with Lite active whose one sheet, in view, places R1 (id 1)
/// and R2 (id 2). The folder lives as long as the returned guard.
fn app_in_lite() -> (Signex, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let path = dir.path().join("a.snxsch");
    let symbol = |reference: &str, id: u128| Symbol {
        uuid: uuid::Uuid::from_u128(id),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        ..Default::default()
    };
    let sheet = SchematicSheet {
        symbols: vec![symbol("R1", 1), symbol("R2", 2)],
        ..Default::default()
    };
    open_with(&mut app.document_state, &path, sheet);
    let id = app.document_state.projects[0].id;
    app.document_state.tabs.push(TabInfo {
        title: "a".to_string(),
        path: path.clone(),
        project_id: Some(id),
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.sync_active_tab();
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = Some("Lite".to_string());
    (app, path, dir)
}

/// The part's own fit in Lite; `None` when Lite sets none.
fn fit_in_lite(app: &Signex, designator: &str) -> Option<bool> {
    app.document_state.projects[0]
        .data
        .variant_settings
        .part(Some("Lite"), PlacedPart::from(designator))
        .and_then(|own| own.fitted)
}

#[test]
fn the_fit_toggle_acts_on_the_selection() {
    assert_eq!(replay_scope("toggle_part_fit"), ReplayScope::OnTargets);
}

#[test]
fn the_fit_toggle_records_its_parts_and_replay_never_takes_the_selection_in_hand() {
    let (mut app, path, _dir) = app_in_lite();
    select(&mut app, &[1]);
    run(&mut app, "toggle_part_fit");
    assert_eq!(fit_in_lite(&app, "R1"), Some(false));
    let row = newest(&app);
    assert_eq!(row.document.as_ref(), Some(&path));
    let json = row.arguments_json().expect("the detail shows the targets");
    let (r1, r2) = (uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
    assert!(json.contains(&r1.to_string()), "R1 is recorded: {json}");
    assert!(!json.contains(&r2.to_string()), "R2 is not: {json}");

    select(&mut app, &[2]);
    replay(&mut app, row.seq);
    assert_eq!(fit_in_lite(&app, "R2"), None, "not the selection");
    assert_eq!(fit_in_lite(&app, "R1"), Some(false), "nor R1");
    assert_not_replayable(&app);
}
