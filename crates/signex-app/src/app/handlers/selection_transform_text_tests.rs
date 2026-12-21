//! The rotate keys and the Active Bar turn a part's text selected on its own
//! (#4070): a parameter text, a designator or a value turns in place, one
//! undo step, the part not at all.

use std::path::PathBuf;

use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Symbol};
use uuid::Uuid;

use crate::app::{EditMsg, Message, Signex, TabInfo, TabKind};

const SHEET: &str = "/w/turn.snxsch";
const PART: u128 = 1;
const TEXT: u128 = 2;

fn app() -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let mut symbol = Symbol {
        uuid: Uuid::from_u128(PART),
        reference: "R1".into(),
        value: "10k".into(),
        position: Point::new(10.0, 10.0),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    let text = symbol.new_field_text("Tolerance", Uuid::from_u128(TEXT));
    symbol.field_texts.push(text);
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        symbols: vec![symbol],
        ..Default::default()
    };
    let path = PathBuf::from(SHEET);
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "turn".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app
}

fn part(app: &Signex) -> &Symbol {
    &app.document_state
        .active_engine()
        .expect("engine")
        .document()
        .symbols[0]
}

#[test]
fn the_rotate_key_turns_a_lone_parameter_text_in_place() {
    let mut app = app();
    let item = SelectedItem::new(Uuid::from_u128(TEXT), SelectedKind::SymbolParamField);
    app.interaction_state.active_canvas_mut().selected = vec![item];
    let at = part(&app).field_texts[0].text.position;
    let _ = app.update(Message::Edit(EditMsg::RotateSelectedCounterclockwise));
    let text = &part(&app).field_texts[0].text;
    assert_eq!(text.rotation, 90.0);
    assert_eq!(text.position, at, "turned in place");
    assert_eq!(part(&app).rotation, 0.0, "the part does not turn");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(part(&app).field_texts[0].text.rotation, 0.0);
}
