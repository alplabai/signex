//! #3137: `toggle_part_fit` acts on the selection, so its row records the
//! parts it toggled, and Replay never acts on whatever is selected when the
//! replay runs. #3372: it is on the safe list; a replay toggles the
//! recorded parts only in the project, active variant and placement it ran
//! in, with the parts and the variant's fits as it found them.

use signex_types::project::{PlacedPart, VariantPart, VariantSettings};
use signex_types::schematic::{SchematicSheet, Symbol};

use super::super::replay::SAFE_COMMANDS;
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
    // On its own result the toggle would take R1 back (#3372).
    let reason = failure(&newest(&app)).to_string();
    assert!(reason.contains("changed after"), "{reason}");
}

/// Lite's fit settings put back as the toggle found them: what an undo of
/// the toggle leaves.
fn put_back(app: &mut Signex, found: &VariantSettings) {
    app.document_state.projects[0].data.variant_settings = found.clone();
}

/// R1 toggled to Not fitted in Lite and put back; the row's seq and the
/// settings it found.
fn toggled_r1_then_put_back(app: &mut Signex) -> (u64, VariantSettings) {
    let found = app.document_state.projects[0].data.variant_settings.clone();
    select(app, &[1]);
    run(app, "toggle_part_fit");
    let seq = newest(app).seq;
    put_back(app, &found);
    (seq, found)
}

#[test]
fn the_fit_toggle_is_on_the_safe_list() {
    assert!(SAFE_COMMANDS.iter().any(|(id, _)| *id == "toggle_part_fit"));
}

#[test]
fn a_replay_toggles_the_recorded_parts_and_not_the_selection() {
    let (mut app, _path, _dir) = app_in_lite();
    let (seq, _) = toggled_r1_then_put_back(&mut app);
    select(&mut app, &[2]);

    replay(&mut app, seq);

    let row = newest(&app);
    assert!(row.seq > seq);
    assert!(!row.outcome.is_failed(), "{:?}", row.outcome);
    assert_eq!(fit_in_lite(&app, "R1"), Some(false), "the recorded part");
    assert_eq!(fit_in_lite(&app, "R2"), None, "not the selection");
    assert_eq!(selected(&app), vec![item(2)], "the selection comes back");
}

#[test]
fn a_replay_in_another_active_variant_is_refused_and_says_so() {
    let (mut app, _path, _dir) = app_in_lite();
    let (seq, _) = toggled_r1_then_put_back(&mut app);
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions.push("Full".to_string());
    data.active_variant = Some("Full".to_string());

    replay(&mut app, seq);

    let reason = failure(&newest(&app)).to_string();
    assert!(reason.contains("active variant is now Full"), "{reason}");
    assert_eq!(fit_in_lite(&app, "R1"), None, "Lite is untouched");
    let full = &app.document_state.projects[0].data.variant_settings;
    let in_full = full.part(Some("Full"), PlacedPart::from("R1"));
    assert!(in_full.is_none(), "and Full too");
}

#[test]
fn a_replay_in_base_is_refused() {
    let (mut app, _path, _dir) = app_in_lite();
    let (seq, found) = toggled_r1_then_put_back(&mut app);
    app.document_state.projects[0].data.active_variant = None;

    replay(&mut app, seq);

    let reason = failure(&newest(&app)).to_string();
    assert!(reason.contains("Switch back to Lite"), "{reason}");
    assert_eq!(
        app.document_state.projects[0].data.variant_settings, found,
        "nothing set"
    );
}

/// For `board_replay::every_listed_command_is_refused_once_its_target_changed`:
/// a fit set on another part of Lite since refuses the toggle's replay.
pub(super) fn refused_once_its_fit_changed() {
    let (mut app, _path, _dir) = app_in_lite();
    let (seq, _) = toggled_r1_then_put_back(&mut app);
    app.document_state.projects[0]
        .data
        .variant_settings
        .parts
        .push(VariantPart {
            variant: "Lite".to_string(),
            designator: "R2".to_string(),
            fitted: Some(false),
            ..VariantPart::default()
        });

    replay(&mut app, seq);

    let reason = failure(&newest(&app)).to_string();
    assert!(
        reason.contains("changed after"),
        "toggle_part_fit: {reason}"
    );
    assert_eq!(fit_in_lite(&app, "R1"), None, "toggle_part_fit wrote R1");
}

#[test]
fn a_replay_once_the_part_changed_on_its_sheet_is_refused() {
    let (mut app, path, _dir) = app_in_lite();
    let (seq, _) = toggled_r1_then_put_back(&mut app);
    move_part(&mut app, 1, 2.54, 0.0);

    replay(&mut app, seq);

    let reason = failure(&newest(&app)).to_string();
    assert!(reason.contains("changed after"), "{reason}");
    assert_eq!(fit_in_lite(&app, "R1"), None);
    assert!(has(&app, &path, 1));
}
