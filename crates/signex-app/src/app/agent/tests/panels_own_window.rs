//! A panel shows the sheet of its own window: an agent's list on another
//! sheet moves neither what Properties shows, nor what is being typed there,
//! nor the selection, the focus or the active tab.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::schematic::{NetParameter, SelectedItem, SelectedKind};

use super::{app_in, call, end_the_wire, interaction_snapshot};
use crate::app::state::WindowKind;
use crate::app::{EditMsg, Message, Signex};
use crate::dock::DockMessage;
use crate::layout_probe::lay_out_inputs;
use crate::panels::{PanelKind, PanelMsg, PortNetParamsMsg};

/// The net of the wire the person has selected on `b`.
const NET: &str = "GND";

fn parameter(name: &str, value: &str) -> NetParameter {
    NetParameter {
        name: name.into(),
        value: value.into(),
    }
}

pub(super) fn send(app: &mut Signex, event: PortNetParamsMsg) {
    let message = PanelMsg::PortNetParams(event);
    let _ = app.update(Message::Dock(DockMessage::Panel(message)));
}

/// The person on `b` types the new name "Current" of the parameter Imax of
/// the selected wire's net. `a` holds the same net and wire id with another
/// value, and a parameter of a net it does not have.
pub(super) fn typing_a_name_on_b(dir: &Path) -> (Signex, PathBuf, PathBuf) {
    let mut app = app_in(dir);
    end_the_wire(&mut app);
    let (a, b) = (dir.join("a.snxsch"), dir.join("b.snxsch"));
    for (sheet, value) in [(&a, "1 A"), (&b, "2 A")] {
        let engine = app.document_state.engines.get_mut(sheet).expect("open");
        let mut document = engine.document().clone();
        document
            .net_parameters
            .insert(NET.into(), vec![parameter("Imax", value)]);
        if sheet == &a {
            document
                .net_parameters
                .insert("LOST".into(), vec![parameter("Vmax", "5 V")]);
        }
        engine.set_document(document);
    }
    app.update_selection_info();
    send(
        &mut app,
        PortNetParamsMsg::ParameterNameTyped {
            name: "Imax".into(),
            text: "Current".into(),
        },
    );
    assert_eq!(shown(&app), typed_on(&b));
    (app, a, b)
}

/// What the Net Parameters section shows: its sheet, the values the sheet
/// holds, the name being typed, and the count of parameters of nets that are
/// not on the sheet.
type Shown = (Option<PathBuf>, Vec<String>, Option<String>, usize);

fn shown(app: &Signex) -> Shown {
    let ctx = &app.document_view.panel_ctx;
    let section = ctx.port_net_params.as_deref();
    let own = section.map_or_else(Vec::new, |section| {
        let own = section.parameters.iter().filter(|row| row.here);
        own.map(|row| row.value.clone()).collect()
    });
    (
        section.and_then(|section| section.sheet.clone()),
        own,
        section.and_then(|section| Some(section.name_draft.as_ref()?.1.clone())),
        ctx.orphan_net_parameters.len(),
    )
}

fn typed_on(b: &Path) -> Shown {
    (
        Some(b.to_path_buf()),
        vec!["2 A".into()],
        Some("Current".into()),
        0,
    )
}

/// The names of the net's parameters on `sheet`.
fn names(app: &Signex, sheet: &Path) -> Vec<String> {
    let document = app.document_state.engines[sheet].document();
    let rows = document.net_parameters.get(NET).into_iter().flatten();
    rows.map(|row| row.name.clone()).collect()
}

pub(super) fn list_on(app: &mut Signex, sheet: &Path, edits: Value) -> Value {
    let revision = app.document_state.engines[sheet].revision();
    call(
        app,
        "apply_edits",
        json!({
            "document": sheet.display().to_string(),
            "expect_revision": revision,
            "edits": edits,
        }),
    )
}

/// The stored rows are filled in the middle of a list on `a`: they stay `b`'s,
/// and so does the typed name.
#[test]
fn net_parameters_filled_during_a_list_on_another_sheet_stay_the_windows() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, a, b) = typing_a_name_on_b(dir.path());

    app.on_edit_target(&a, |app| {
        app.update_selection_info();
        assert_eq!(shown(app), typed_on(&b), "in the middle of the list");
    });

    assert_eq!(shown(&app), typed_on(&b), "after it");
    assert_eq!(names(&app, &a), ["Imax"]);
    assert_eq!(names(&app, &b), ["Imax"]);
}

/// The text boxes a Properties panel in a window of its own draws.
fn boxes(app: &Signex, window: iced::window::Id) -> Vec<String> {
    let size = iced::Size::new(420.0, 900.0);
    let inputs = lay_out_inputs(app.view(window), size);
    inputs.into_iter().map(|input| input.text).collect()
}

/// Properties detached into its own window follows the main window's sheet,
/// not the one a list edits, and Enter there renames on that sheet.
#[test]
fn a_detached_properties_stays_on_the_main_windows_sheet_during_a_list() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, a, b) = typing_a_name_on_b(dir.path());
    let detached = iced::window::Id::unique();
    let kind = WindowKind::DetachedPanel(PanelKind::Properties);
    app.ui_state.windows.insert(detached, kind);
    let before = boxes(&app, detached);
    for text in ["Current", "2 A"] {
        assert!(before.iter().any(|shown| shown == text), "{before:?}");
    }

    app.on_edit_target(&a, |app| {
        app.update_selection_info();
        assert_eq!(boxes(app, detached), before, "in the middle of the list");
    });
    assert_eq!(boxes(&app, detached), before, "after it");

    let name = "Imax".into();
    send(&mut app, PortNetParamsMsg::ParameterNameSubmitted { name });
    assert_eq!(names(&app, &b), ["Current"], "the main window's sheet");
    assert_eq!(names(&app, &a), ["Imax"], "not the list's");
}

/// The Repeat rows of the selected sheet symbol, where `a` holds a symbol of
/// the same id under another name.
#[test]
fn repeat_rows_filled_during_a_list_on_another_sheet_stay_the_windows() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    end_the_wire(&mut app);
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    let symbol = app.document_state.engines[&b].document().child_sheets[0].uuid;
    let rename = Command::ModifyChildSheet {
        sheet_id: symbol,
        name: Some("Elsewhere".into()),
        filename: None,
    };
    let engine = app.document_state.engines.get_mut(&a).expect("a");
    engine.execute(rename).expect("renamed on a");
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(symbol, SelectedKind::ChildSheet)];
    app.update_selection_info();
    let designator = |app: &Signex| {
        let rows = &app.document_view.panel_ctx.compiled_design.sheet_symbol;
        rows.as_ref().map(|rows| rows.designator.clone())
    };
    assert_eq!(designator(&app).as_deref(), Some("Power"));

    app.on_edit_target(&a, |app| {
        app.update_selection_info();
        assert_eq!(designator(app).as_deref(), Some("Power"), "in the middle");
    });

    assert_eq!(designator(&app).as_deref(), Some("Power"), "after it");
}

/// A whole list from an agent, landed and refused: the window stays as it
/// was, and Enter afterwards renames on the window's own sheet, as one step
/// that undo and redo take without touching the agent's.
#[test]
fn an_agents_list_on_another_sheet_leaves_the_window_and_its_typing_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, a, b) = typing_a_name_on_b(dir.path());
    let window = interaction_snapshot(&app);
    let junctions = |app: &Signex| {
        let document = app.document_state.engines[&a].document();
        document.junctions.len()
    };
    let before = junctions(&app);

    let place = json!({"id": "place_junction", "args": {"at": [20, 20]}});
    let unknown_pin = json!({"id": "place_junction", "args": {"at": "R99.1"}});
    let refused = list_on(&mut app, &a, json!([place, unknown_pin]));
    assert_ne!(refused["status"], "answered", "{refused}");
    assert_eq!(junctions(&app), before, "nothing landed");
    assert_eq!(shown(&app), typed_on(&b), "after the refused list");
    assert_eq!(interaction_snapshot(&app), window);

    let landed = list_on(&mut app, &a, json!([place]));
    assert_eq!(landed["status"], "answered", "{landed}");
    assert_eq!(junctions(&app), before + 1);
    assert_eq!(shown(&app), typed_on(&b), "after the landed list");
    assert_eq!(interaction_snapshot(&app), window);

    send(
        &mut app,
        PortNetParamsMsg::ParameterNameSubmitted {
            name: "Imax".into(),
        },
    );
    assert_eq!(names(&app, &b), ["Current"], "the window's sheet");
    assert_eq!(names(&app, &a), ["Imax"], "not the agent's");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(names(&app, &b), ["Imax"]);
    let _ = app.update(Message::Edit(EditMsg::Redo));
    assert_eq!(names(&app, &b), ["Current"]);
    assert_eq!(junctions(&app), before + 1, "the agent's step stayed");
}
