//! `preview_edits` and `clear_preview` on the agent socket: an edit list run
//! on a throwaway copy of a sheet and kept as a pending ghost. A read: the
//! sheet, its history and its revision stay as they were.

use serde_json::{Value, json};
use signex_commands::capability::{Capability, capability_of};

use super::{app_at_work, call, path, revision};
use crate::app::Signex;
use crate::app::command::CommandOutcome;
use crate::command::catalog::metadata_for_str;
use crate::keymap::AppCommandId;

const SHEET: &str = "b.snxsch";

fn junction_list(app: &Signex) -> Value {
    junction_list_on(app, SHEET)
}

fn junction_list_on(app: &Signex, file: &str) -> Value {
    json!({
        "document": path(file).display().to_string(),
        "expect_revision": revision(app, file),
        "edits": [{"id": "place_junction", "args": {"at": [20, 20]}}],
    })
}

fn junctions(app: &Signex) -> usize {
    app.document_state.engines[&path(SHEET)]
        .document()
        .junctions
        .len()
}

fn previewed(app: &mut Signex) -> Value {
    let args = junction_list(app);
    let reply = call(app, "preview_edits", args);
    assert_eq!(reply["status"], "answered", "{reply}");
    reply["data"].clone()
}

#[test]
fn a_preview_leaves_the_document_and_its_revision_unchanged() {
    let mut app = app_at_work();
    let at = revision(&app, SHEET);
    let before = junctions(&app);
    let dirty = app.document_state.is_document_dirty(&path(SHEET));

    let data = previewed(&mut app);

    assert_eq!(data["previewed"], true, "{data}");
    assert_eq!(revision(&app, SHEET), at, "the revision did not move");
    assert_eq!(junctions(&app), before, "the sheet holds no new junction");
    assert_eq!(app.document_state.is_document_dirty(&path(SHEET)), dirty);
    assert!(
        app.document_state.agent_edits.labels.is_empty(),
        "no undo step"
    );
    // Nothing was consumed: the same list applies at the same revision.
    let args = junction_list(&app);
    let applied = call(&mut app, "apply_edits", args);
    assert_eq!(applied["status"], "answered", "{applied}");
    assert_eq!(applied["data"]["changed"], true, "{applied}");
    assert_eq!(junctions(&app), before + 1);
}

#[test]
fn the_ghost_holds_the_previewed_objects() {
    let mut app = app_at_work();
    let data = previewed(&mut app);

    let added = data["added"].as_array().expect("a list of ids");
    assert_eq!(added.len(), 1, "{data}");
    assert!(
        data["changed"].as_array().is_some_and(Vec::is_empty),
        "{data}"
    );
    assert!(
        data["removed"].as_array().is_some_and(Vec::is_empty),
        "{data}"
    );

    let preview = (app.document_state.live_preview(&path(SHEET))).expect("a preview is kept");
    assert_eq!(preview.added.len(), 1);
    assert_eq!(preview.sheet.junctions.len(), 1, "the previewed junction");
    assert_eq!(
        added[0].as_str(),
        Some(preview.sheet.junctions[0].uuid.to_string().as_str())
    );
    // The canvas of the sheet draws it, and no other sheet's.
    let layer = (app.canvas_mark_layer(Some(path(SHEET).as_path()))).expect("a layer");
    assert!(layer.pending.is_some());
    let other = app.canvas_mark_layer(Some(path("a.snxsch").as_path()));
    assert!(other.is_none_or(|layer| layer.pending.is_none()));
}

#[test]
fn a_stale_revision_is_refused_and_leaves_no_ghost() {
    let mut app = app_at_work();
    let stale = junction_list(&app);
    let moved = call(&mut app, "apply_edits", stale.clone());
    assert_eq!(moved["status"], "answered", "{moved}");
    let at = revision(&app, SHEET);

    let reply = call(&mut app, "preview_edits", stale);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(
        reason.contains("the document changed since revision"),
        "{reason}"
    );
    assert!(app.document_state.live_preview(&path(SHEET)).is_none());
    assert_eq!(revision(&app, SHEET), at);
}

#[test]
fn clear_preview_removes_the_ghost() {
    let mut app = app_at_work();
    previewed(&mut app);
    assert!(app.document_state.live_preview(&path(SHEET)).is_some());

    let args = json!({"document": path(SHEET).display().to_string()});
    let cleared = call(&mut app, "clear_preview", args.clone());
    assert_eq!(cleared["status"], "answered", "{cleared}");
    assert_eq!(cleared["data"]["cleared"], true, "{cleared}");
    assert!(app.document_state.live_preview(&path(SHEET)).is_none());

    let again = call(&mut app, "clear_preview", args);
    assert_eq!(again["data"]["cleared"], false, "{again}");
}

#[test]
fn a_change_of_the_document_removes_the_ghost() {
    let mut app = app_at_work();
    previewed(&mut app);
    let args = junction_list(&app);

    let applied = call(&mut app, "apply_edits", args);

    assert_eq!(applied["status"], "answered", "{applied}");
    assert!(app.document_state.live_preview(&path(SHEET)).is_none());
    assert!(
        app.document_state.agent_edits.previews.is_empty(),
        "the entry went with the change, not only its revision check"
    );
}

#[test]
fn a_preview_on_one_sheet_leaves_the_other_sheets_ghost_alone() {
    let mut app = app_at_work();
    previewed(&mut app);
    let other = json!({"document": path("a.snxsch").display().to_string()});

    let cleared = call(&mut app, "clear_preview", other);

    assert_eq!(cleared["data"]["cleared"], false, "{cleared}");
    assert!(app.document_state.live_preview(&path(SHEET)).is_some());
}

const OTHER: &str = "a.snxsch";

fn previewed_on(app: &mut Signex, file: &str) {
    let args = junction_list_on(app, file);
    let reply = call(app, "preview_edits", args);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["previewed"], true, "{reply}");
}

fn close(app: &mut Signex, file: &str) -> Value {
    let args = json!({"document": path(file).display().to_string()});
    call(app, "close_active_document", args)
}

fn has_entry(app: &Signex, sheet: &std::path::Path) -> bool {
    app.document_state.agent_edits.previews.contains_key(sheet)
}

/// The sheet's revision, undo position and redo, and the agent's steps.
fn history_of(app: &Signex, file: &str) -> (u64, usize, bool, bool, usize) {
    let engine = &app.document_state.engines[&path(file)];
    (
        engine.revision(),
        engine.undo_position(),
        engine.can_undo(),
        engine.can_redo(),
        app.document_state.agent_edits.labels.len(),
    )
}

#[test]
fn closing_a_sheet_drops_its_preview_entry() {
    let mut app = app_at_work();
    let a = path(OTHER);
    previewed_on(&mut app, OTHER);
    previewed(&mut app);

    let closed = close(&mut app, OTHER);

    assert_eq!(closed["status"], "ran", "{closed}");
    assert!(
        !app.document_state.engines.contains_key(&a),
        "the engine went"
    );
    assert!(!has_entry(&app, &a), "the entry went with the sheet");
    assert!(
        app.document_state.live_preview(&path(SHEET)).is_some(),
        "another sheet's preview stays"
    );
}

/// A dirty sheet parks on close: its engine, and so its preview, stay.
#[test]
fn a_parked_close_keeps_the_preview_with_its_engine() {
    let mut app = app_at_work();
    let a = path(OTHER);
    let mut edit = junction_list_on(&app, OTHER);
    edit["edits"][0]["args"]["at"] = json!([30, 30]);
    assert_eq!(call(&mut app, "apply_edits", edit)["status"], "answered");
    previewed_on(&mut app, OTHER);

    assert_eq!(close(&mut app, OTHER)["status"], "ran");

    assert!(app.document_state.is_document_dirty(&a), "parked dirty");
    assert!(app.document_state.live_preview(&a).is_some());
}

/// Refused at the request gate, and then (PR #4148 review) by the close
/// route itself past that gate: neither drops the preview.
#[test]
fn a_refused_close_keeps_the_preview_and_changes_nothing() {
    let mut app = app_at_work();
    let a = path(OTHER);
    previewed_on(&mut app, OTHER);
    let timing = &mut app.document_view.panel_ctx.annotation.timing;
    timing
        .owed
        .push(super::timing_draft_close::draft_on(&a, true));
    let history = history_of(&app, OTHER);
    let dirty = app.document_state.is_document_dirty(&a);
    let tabs = app.document_state.tabs.len();

    let refused = close(&mut app, OTHER);

    assert_eq!(refused["status"], "refused", "{refused}");
    let gate = "holds the person's pending timing source draft; it stays open";
    let reason = refused["reason"].as_str().unwrap_or_default();
    assert!(reason.contains(gate), "the request gate: {refused}");
    assert_eq!(app.document_state.tabs.len(), tabs, "the tab stays");
    assert_eq!(history_of(&app, OTHER), history, "no revision or step");
    assert_eq!(app.document_state.is_document_dirty(&a), dirty);
    assert!(has_entry(&app, &a));
    assert!(app.document_state.live_preview(&a).is_some(), "still shown");

    let routed = super::timing_draft_close::close_route(&mut app, &a);

    // The close route's own refusal, which names the sheet; the gate's does
    // not.
    let CommandOutcome::Disabled { reason } = routed else {
        panic!("the close route did not refuse it: {routed:?}");
    };
    let reason = signex_i18n::RenderTranslatable::render_en_us(&reason);
    let route = format!("holds the person's pending timing source draft on {OTHER}; it stays open");
    assert!(reason.contains(&route), "the close route: {reason}");
    assert_eq!(app.document_state.tabs.len(), tabs, "the tab stays");
    assert_eq!(history_of(&app, OTHER), history, "no revision or step");
    assert_eq!(app.document_state.is_document_dirty(&a), dirty);
    assert!(has_entry(&app, &a));
    assert!(app.document_state.live_preview(&a).is_some(), "still shown");
}

/// A rename keeps the sheet, so its preview moves with it; a sheet opened
/// later at the old name shows none.
#[test]
fn a_renamed_sheet_keeps_its_preview_under_the_new_path() {
    let mut app = app_at_work();
    let a = path(OTHER);
    let moved = path("a-moved.snxsch");
    previewed_on(&mut app, OTHER);
    let added = app.document_state.agent_edits.previews[&a].added.clone();

    app.rekey_document(&a, &moved);

    assert!(!has_entry(&app, &a), "nothing left at the old path");
    let preview = app.document_state.live_preview(&moved).expect("moved");
    assert_eq!(preview.added, added);
    super::fixture::add_sheet_with(&mut app, &a, super::sheet(0x4148));
    assert!(app.document_state.live_preview(&a).is_none());
    assert!(
        !has_entry(&app, &a),
        "the new sheet at the old name has none"
    );
}

/// Save As moves the sheet's engine, and its preview with it.
#[test]
fn save_as_moves_the_preview_to_the_new_path() {
    let mut app = app_at_work();
    let b = path(SHEET);
    let to = path("b-copy.snxsch");
    previewed(&mut app);

    assert!(app.rekey_active_schematic(to.clone(), |_| false));

    assert!(!has_entry(&app, &b));
    assert!(app.document_state.live_preview(&to).is_some());
}

#[test]
fn the_preview_commands_are_reads_and_open_on_the_agent_socket() {
    let mut app = app_at_work();
    for id in ["preview_edits", "clear_preview"] {
        let meta = metadata_for_str(id).expect("a catalog row");
        assert!(!meta.flags.mutates_doc, "{id}");
        let capability = capability_of(meta).expect("classified");
        assert_eq!(capability, Capability::Read, "{id}");
        assert_eq!(
            capability.permission_class(),
            crate::keymap::permission::PermissionClass::Read,
            "{id}"
        );
        let command = AppCommandId::new(id).expect("a valid id");
        let refusal = super::super::allow::refusal(&app.commands, &command);
        assert_eq!(refusal, None, "{id}");
    }
    // And the socket answers one.
    previewed(&mut app);
}
