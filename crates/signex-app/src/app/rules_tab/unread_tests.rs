//! #4210, Caner (2026-12-22): a fab tier preset replaces a stored router
//! tool diameter and min slot this build could not read, in its one rules
//! undo step; the undo brings both unread values back. A rule edit that
//! does not set them keeps them.

use serde_json::{Value, json};
use signex_types::project::{UnreadSetting, encode_project};

use super::matrix_tests::{answer, app_with_board, command, open, undo_steps};
use crate::app::Signex;

fn unread(app: &Signex, setting: UnreadSetting) -> Option<Value> {
    let data = &app.document_state.projects[0].data;
    data.unread(setting).map(|value| value.raw().clone())
}

/// `app_with_board` whose project file holds a router tool diameter and a
/// min slot this build cannot read.
fn app_with_unread(dir: &tempfile::TempDir) -> (Signex, crate::app::state::ProjectId) {
    let (mut app, id) = app_with_board(dir);
    let project = &mut app.document_state.projects[0];
    let reread = crate::app::project_open_notes::tests::reread;
    project.data = reread(&project.data, &project.path, |v: &mut serde_json::Value| {
        v["router_tool_diameter"] = json!("wide");
        v["rules"]["min_slot"] = json!("0.8 mm");
    });
    (app, id)
}

#[test]
fn a_tier_preset_replaces_an_unread_router_tool_diameter_and_undo_brings_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_unread(&dir);
    let router = UnreadSetting::RouterToolDiameter;
    assert_eq!(unread(&app, router), Some(json!("wide")));
    open(&mut app);

    let _ = answer(&mut app, "rules_preset_apply", &["preset=tier:hdi"]);
    let data = &app.document_state.projects[0].data;
    assert_eq!(data.router_tool_diameter(), Some(1.0));
    assert_eq!(unread(&app, router), None, "the preset replaces it");
    assert_eq!(undo_steps(&app, id), 1);

    command(&mut app, "undo");
    assert_eq!(
        app.document_state.projects[0].data.router_tool_diameter(),
        None
    );
    assert_eq!(
        unread(&app, router),
        Some(json!("wide")),
        "undo brings it back"
    );
    command(&mut app, "redo");
    assert_eq!(unread(&app, router), None);
}

#[test]
fn a_tier_preset_replaces_an_unread_min_slot_and_undo_brings_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _id) = app_with_unread(&dir);
    let slot = UnreadSetting::MinSlot;
    assert_eq!(unread(&app, slot), Some(json!("0.8 mm")));
    open(&mut app);

    let _ = answer(&mut app, "rules_preset_apply", &["preset=tier:hdi"]);
    let rules = app.document_state.projects[0].data.rules.clone();
    assert_eq!(rules.and_then(|r| r.min_slot()), Some(0.5));
    assert_eq!(unread(&app, slot), None, "the preset replaces it");
    let saved = encode_project(&app.document_state.projects[0].data).unwrap();
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["rules"]["min_slot"], json!(0.5));

    command(&mut app, "undo");
    assert_eq!(
        unread(&app, slot),
        Some(json!("0.8 mm")),
        "undo brings it back"
    );
}

/// A rule edit that sets neither keeps both values unread and written.
#[test]
fn a_rule_edit_that_sets_neither_keeps_them() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_unread(&dir);
    let mut rules = app.document_state.projects[0].data.rules.clone();
    if let Some(rules) = rules.as_mut() {
        rules.drc.dsl = Some(format!("{}\n", rules.drc.dsl.clone().unwrap_or_default()));
    }
    app.replace_rules_of(id, rules, true).expect("stored");
    assert_eq!(undo_steps(&app, id), 1, "the edit is a step");
    assert_eq!(
        unread(&app, UnreadSetting::RouterToolDiameter),
        Some(json!("wide"))
    );
    assert_eq!(unread(&app, UnreadSetting::MinSlot), Some(json!("0.8 mm")));
    let saved = encode_project(&app.document_state.projects[0].data).unwrap();
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["router_tool_diameter"], json!("wide"));
    assert_eq!(saved["rules"]["min_slot"], json!("0.8 mm"));
}
