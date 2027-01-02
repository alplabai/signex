//! An agent's edit on the sheet the person looks at: Properties shows the new
//! values of the selected object, and keeps what the person is typing. Text
//! whose object the edit took away is never written, and Messages quotes it.

use std::path::{Path, PathBuf};

use iced::window::Id;
use serde_json::{Value, json};
use signex_engine::MultiEdit;
use signex_types::schematic::{SelectedItem, SelectedKind, Symbol};

use super::panels_own_window::{list_on, send, typing_a_name_on_b};
use super::{WIRE_A, app_in, call, end_the_wire, uid};
use crate::app::state::WindowKind;
use crate::app::{EditMsg, Message, Signex};
use crate::diagnostics::recent_entries;
use crate::dock::DockMessage;
use crate::panels::{MultiEditMsg, MultiField, PanelMsg, PortNetParamsMsg};

const R1: uuid::Uuid = uuid::Uuid::from_u128(0x2326_0001);
const R2: uuid::Uuid = uuid::Uuid::from_u128(0x2326_0002);

/// The fixture with the resistors R1 and R2 of 10k on `b`, the sheet in view,
/// and `selected` of them selected.
fn app_selecting(dir: &Path, selected: &[uuid::Uuid]) -> (Signex, PathBuf) {
    let mut app = app_in(dir);
    end_the_wire(&mut app);
    let b = dir.join("b.snxsch");
    let engine = app.document_state.engines.get_mut(&b).expect("b");
    let mut document = engine.document().clone();
    for (uuid, reference) in [(R1, "R1"), (R2, "R2")] {
        document.symbols.push(Symbol {
            uuid,
            lib_id: "Device:R".into(),
            reference: reference.into(),
            value: "10k".into(),
            ..Default::default()
        });
    }
    engine.set_document(document);
    let items = selected.iter();
    app.interaction_state.active_canvas_mut().selected = items
        .map(|id| SelectedItem::new(*id, SelectedKind::Symbol))
        .collect();
    app.update_selection_info();
    (app, b)
}

/// The agent sets the value of R1 on `sheet` in an edit list; its reply.
fn agent_sets_r1(app: &mut Signex, sheet: &Path, value: &str) -> Value {
    let revision = app.document_state.engines[sheet].revision();
    let args = json!({"id": R1.to_string(), "field": "value", "value": value});
    let reply = call(
        app,
        "apply_edits",
        json!({
            "document": sheet.display().to_string(),
            "expect_revision": revision,
            "edits": [{"id": "set_object_text", "args": args}],
        }),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    reply
}

fn shown_value(app: &Signex) -> Option<&str> {
    let info = &app.document_view.panel_ctx.selection_info;
    let row = info.iter().find(|(key, _)| key == "Value");
    row.map(|(_, value)| value.as_str())
}

#[test]
fn properties_shows_the_value_an_agents_list_set_and_its_revert() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = app_selecting(dir.path(), &[R1]);
    assert_eq!(shown_value(&app), Some("10k"));

    let reply = agent_sets_r1(&mut app, &b, "4k7");
    assert_eq!(shown_value(&app), Some("4k7"));

    let group = &reply["data"]["group"];
    let document = b.display().to_string();
    let args = json!({"document": document, "group": group});
    let reverted = call(&mut app, "revert", args);
    assert_eq!(reverted["status"], "answered", "{reverted}");
    assert_eq!(shown_value(&app), Some("10k"));
}

/// The group's rows follow the edit, and a value typed for both parts but not
/// entered is still in its box.
#[test]
fn a_value_typed_for_two_parts_stays_when_an_agent_edits_one_of_them() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = app_selecting(dir.path(), &[R1, R2]);
    let _ = app.update(Message::Dock(typing_a_value()));
    let value = |app: &Signex| {
        let groups = &app.document_view.panel_ctx.multi_groups;
        let symbols = groups.symbols.as_ref().expect("two parts");
        symbols.value.same().cloned()
    };
    assert_eq!(value(&app).as_deref(), Some("10k"));

    agent_sets_r1(&mut app, &b, "4k7");

    assert_eq!(value(&app), None, "the two values differ now");
    let typed = app.document_view.panel_ctx.multi_draft.as_ref();
    let typed = typed.map(|(field, text)| (field, text.as_str()));
    assert!(
        matches!(typed, Some((MultiField::SymbolValue, "22k"))),
        "{typed:?}"
    );
}

/// A revert runs outside an edit list and keeps the typed value all the same.
#[test]
fn a_value_typed_for_two_parts_stays_when_an_agent_reverts_its_list() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = app_selecting(dir.path(), &[R1, R2]);
    let reply = agent_sets_r1(&mut app, &b, "4k7");
    let _ = app.update(Message::Dock(typing_a_value()));

    let document = b.display().to_string();
    let args = json!({"document": document, "group": &reply["data"]["group"]});
    let reverted = call(&mut app, "revert", args);

    assert_eq!(reverted["status"], "answered", "{reverted}");
    let ctx = &app.document_view.panel_ctx;
    let symbols = ctx.multi_groups.symbols.as_ref().expect("two parts");
    assert_eq!(symbols.value.same().map(String::as_str), Some("10k"));
    let typed = ctx.multi_draft.as_ref().map(|(_, text)| text.as_str());
    assert_eq!(typed, Some("22k"));
}

/// The person's own edit of another field ends the typing, here and in an
/// undocked window on the same sheet, and no line quotes the text.
#[test]
fn a_value_typed_for_two_parts_goes_with_the_persons_own_edit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = app_selecting(dir.path(), &[R1, R2]);
    let parts = [R1, R2].map(|id| SelectedItem::new(id, SelectedKind::Symbol));
    let window = undocked_on(&mut app, &b, parts.to_vec());
    let typing = || {
        let typing = MultiEditMsg::DraftChanged(MultiField::SymbolValue, "ValueOfPerson".into());
        DockMessage::Panel(PanelMsg::MultiEdit(typing))
    };
    send_in(&mut app, window, typing());
    let _ = app.update(Message::Dock(typing()));
    assert!(app.document_view.panel_ctx.multi_draft.is_some());
    let in_window = |app: &Signex| {
        let ctx = &app.document_view.window_panel_ctx[&window];
        ctx.multi_draft.is_some()
    };
    assert!(in_window(&app));

    let picked = MultiEditMsg::Picked(MultiEdit::SymbolDnp(true));
    let picked = DockMessage::Panel(PanelMsg::MultiEdit(picked));
    let _ = app.update(Message::Dock(picked));
    app.refresh_window_panel_ctxs(None);

    let document = app.document_state.engines[&b].document();
    let is_part = |symbol: &&Symbol| [R1, R2].contains(&symbol.uuid);
    let mut edited = document.symbols.iter().filter(is_part);
    assert!(edited.all(|symbol| symbol.dnp && symbol.value == "10k"));
    assert!(app.document_view.panel_ctx.multi_draft.is_none());
    assert!(!in_window(&app));
    let entries = recent_entries();
    let quoted = entries.iter().any(|e| e.message.contains("ValueOfPerson"));
    assert!(!quoted);
}

/// The person types the value "22k" for every selected part.
fn typing_a_value() -> DockMessage {
    let typing = MultiEditMsg::DraftChanged(MultiField::SymbolValue, "22k".into());
    DockMessage::Panel(PanelMsg::MultiEdit(typing))
}

fn deletion_of(id: uuid::Uuid) -> Value {
    json!([{"id": "delete_selection", "args": {"ids": [id.to_string()]}}])
}

/// The one line of Messages that quotes `typed`, a text no other test types.
/// The agent's `reply` holds neither the text nor the line.
fn line_for_the_person(typed: &str, reply: &Value) -> String {
    let wire = reply.to_string();
    assert!(!wire.contains(typed), "{wire}");
    assert!(!wire.contains("was not applied"), "{wire}");
    let entries = recent_entries().into_iter().map(|entry| entry.message);
    let lines: Vec<String> = entries.filter(|line| line.contains(typed)).collect();
    let [line] = lines.as_slice() else {
        panic!("one line: {lines:?}");
    };
    line.clone()
}

fn type_name(app: &mut Signex, text: &str) {
    let (name, text) = ("Imax".into(), text.into());
    send(app, PortNetParamsMsg::ParameterNameTyped { name, text });
}

/// The names of all net parameters `sheet` holds, whatever their net.
fn stored_names(app: &Signex, sheet: &Path) -> Vec<String> {
    let document = app.document_state.engines[sheet].document();
    let rows = document.net_parameters.values().flatten();
    rows.map(|row| row.name.clone()).collect()
}

/// How many undo steps the group of `reply` holds on `sheet`.
fn steps_of(app: &Signex, sheet: &Path, reply: &Value) -> usize {
    assert_eq!(reply["status"], "answered", "{reply}");
    let group = reply["data"]["group"].as_u64().expect("a group");
    let group = signex_engine::UndoGroupId::new(group);
    app.document_state.engines[sheet].undo_group_len(group)
}

/// The steps of the same list when nobody is typing.
fn steps_without_typing(removed: uuid::Uuid) -> usize {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _, b) = typing_a_name_on_b(dir.path());
    let name = "Imax".into();
    send(&mut app, PortNetParamsMsg::ParameterNameCancelled { name });
    let reply = list_on(&mut app, &b, deletion_of(removed));
    steps_of(&app, &b, &reply)
}

/// The agent removes `removed` while the name `typed` is typed for Imax: the
/// name is written neither with the agent's step nor later, and one line
/// quotes it and says `why`.
fn assert_a_typed_name_is_dropped(removed: uuid::Uuid, typed: &str, why: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _, b) = typing_a_name_on_b(dir.path());
    type_name(&mut app, typed);

    let reply = list_on(&mut app, &b, deletion_of(removed));

    assert_eq!(steps_of(&app, &b, &reply), steps_without_typing(removed));
    assert_eq!(stored_names(&app, &b), ["Imax"]);
    let revision = app.document_state.engines[&b].revision();
    assert_eq!(reply["data"]["revision"], revision, "{reply}");

    type_name(&mut app, "Later");
    let name = "Imax".into();
    send(&mut app, PortNetParamsMsg::ParameterNameSubmitted { name });
    app.update_selection_info();
    assert_eq!(stored_names(&app, &b), ["Imax"], "nor later");
    assert_eq!(app.document_state.engines[&b].revision(), revision);

    let line = line_for_the_person(typed, &reply);
    assert!(line.contains(why), "{line}");
    // The catalog closes each argument with an invisible isolation mark.
    let shown = line.trim_end_matches('\u{2069}');
    assert!(shown.ends_with(typed), "whole: {line}");
}

#[test]
fn a_typed_name_is_not_applied_when_an_agent_deletes_the_selected_wire() {
    assert_a_typed_name_is_dropped(uid(WIRE_A), "NameOfWire", "no longer on the sheet");
}

/// The person's own delete is their act: the name is committed as ever, by
/// the next change of the selection, and no line says otherwise.
#[test]
fn a_typed_name_is_still_committed_after_the_persons_own_delete() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _, b) = typing_a_name_on_b(dir.path());
    app.interaction_state.current_tool = crate::app::Tool::Select;
    type_name(&mut app, "NameOfPerson");

    let _ = app.update(Message::Edit(EditMsg::DeleteSelected));
    app.replace_selection(Vec::new());

    let document = app.document_state.engines[&b].document();
    assert!(document.wires.iter().all(|wire| wire.uuid != uid(WIRE_A)));
    assert_eq!(stored_names(&app, &b), ["NameOfPerson"]);
    let entries = recent_entries();
    let said = entries.iter().map(|entry| entry.message.as_str());
    let dropped = said.filter(|line| line.contains("NameOfPerson") && line.contains("not applied"));
    assert_eq!(dropped.count(), 0);
}

#[test]
fn a_typed_name_is_not_applied_when_an_agent_deletes_the_label_that_names_the_net() {
    let sheet = crate::app::command::queries::tests::sheet(super::SHEET_B);
    let label = sheet.labels.iter().find(|label| label.text == "GND");
    let label = label.expect("the net's label").uuid;
    assert_a_typed_name_is_dropped(label, "NameOfLabel", "no longer has a name");
}

#[test]
fn a_value_typed_for_two_parts_is_quoted_when_an_agent_deletes_one_of_them() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = app_selecting(dir.path(), &[R1, R2]);
    let typing = MultiEditMsg::DraftChanged(MultiField::SymbolValue, "ValueOfTwo".into());
    let typing = DockMessage::Panel(PanelMsg::MultiEdit(typing));
    let _ = app.update(Message::Dock(typing));

    let reply = list_on(&mut app, &b, deletion_of(R2));

    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(app.document_view.panel_ctx.multi_draft.is_none());
    let document = app.document_state.engines[&b].document();
    let r1 = document.symbols.iter().find(|symbol| symbol.uuid == R1);
    assert_eq!(r1.map(|symbol| symbol.value.as_str()), Some("10k"));
    let line = line_for_the_person("ValueOfTwo", &reply);
    assert!(line.contains("an edit removed one of them"), "{line}");
}

/// An undocked window on `sheet` with `selected` selected in it.
fn undocked_on(app: &mut Signex, sheet: &Path, selected: Vec<SelectedItem>) -> Id {
    let window = Id::unique();
    let kind = WindowKind::UndockedTab {
        path: sheet.to_path_buf(),
        title: "undocked".into(),
    };
    app.ui_state.windows.insert(window, kind);
    let mut slot = crate::canvas::CanvasSlot::new();
    slot.selected = selected;
    slot.set_render_cache(Some(
        crate::schematic_runtime::SchematicRenderCache::from_sheet(
            app.document_state.engines[sheet].document(),
        ),
    ));
    app.interaction_state.canvases.insert(window, slot);
    app.refresh_window_panel_ctxs(None);
    drop(app.run_in_window(window, true, |app| {
        app.update_selection_info();
        iced::Task::none()
    }));
    window
}

fn send_in(app: &mut Signex, window: Id, message: DockMessage) {
    let scoped = DockMessage::ScopedToWindow(window, Box::new(message));
    let _ = app.update(Message::Dock(scoped));
}

#[test]
fn a_name_typed_in_an_undocked_window_is_not_applied_when_an_agent_deletes_its_wire() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, a, _) = typing_a_name_on_b(dir.path());
    let wire = SelectedItem::new(uid(WIRE_A), SelectedKind::Wire);
    let window = undocked_on(&mut app, &a, vec![wire]);
    let (name, text) = ("Imax".into(), "NameInWindow".into());
    let typing = PortNetParamsMsg::ParameterNameTyped { name, text };
    let typing = DockMessage::Panel(PanelMsg::PortNetParams(typing));
    send_in(&mut app, window, typing);
    let section = &app.document_view.window_panel_ctx[&window].port_net_params;
    let draft = section.as_ref().and_then(|s| s.name_draft.clone());
    assert_eq!(draft, Some(("Imax".into(), "NameInWindow".into())));

    let reply = list_on(&mut app, &a, deletion_of(uid(WIRE_A)));
    app.refresh_window_panel_ctxs(None);

    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(stored_names(&app, &a), ["Imax", "Vmax"]);
    let line = line_for_the_person("NameInWindow", &reply);
    assert!(line.contains("no longer on the sheet"), "{line}");
}

#[test]
fn a_value_typed_in_an_undocked_window_stays_when_an_agent_edits_one_of_the_parts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = app_selecting(dir.path(), &[]);
    let parts = [R1, R2].map(|id| SelectedItem::new(id, SelectedKind::Symbol));
    let window = undocked_on(&mut app, &b, parts.to_vec());
    send_in(&mut app, window, typing_a_value());

    agent_sets_r1(&mut app, &b, "4k7");
    app.refresh_window_panel_ctxs(None);

    let ctx = &app.document_view.window_panel_ctx[&window];
    let symbols = ctx.multi_groups.symbols.as_ref().expect("two parts");
    assert_eq!(symbols.value.same(), None, "the two values differ now");
    let typed = ctx.multi_draft.as_ref().map(|(_, text)| text.as_str());
    assert_eq!(typed, Some("22k"));
}
