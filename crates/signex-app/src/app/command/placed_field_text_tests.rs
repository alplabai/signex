//! #4070: the eye of a part's Parameters row shows and hides the
//! parameter's text on the sheet, one undo step each; Properties reads the
//! shown state back from the selection.

use signex_types::schematic::{SelectedItem, SelectedKind};
use uuid::Uuid;

use super::placed_move_tests::{app_with, doc, resistor_with};
use crate::app::Signex;

fn press_eye(app: &mut Signex, r1: Uuid, shown: bool) {
    use crate::panels::{PanelMsg, PlacedEditMsg};
    let item = SelectedItem::new(r1, SelectedKind::Symbol);
    app.interaction_state.active_canvas_mut().selected = vec![item];
    app.update_selection_info();
    let msg = PlacedEditMsg::ParameterShownToggled {
        item,
        name: "Tolerance".into(),
        shown,
    };
    let _ = app.update(crate::app::Message::Dock(crate::dock::DockMessage::Panel(
        PanelMsg::PlacedEdit(msg),
    )));
}

fn shows(app: &Signex, r1: Uuid) -> bool {
    let part = doc(app).symbols.iter().find(|s| s.uuid == r1);
    part.expect("R1").shows_field_text("Tolerance")
}

#[test]
fn the_eye_shows_and_hides_the_parameter_text() {
    let (mut sheet, r1) = resistor_with(Vec::new());
    sheet.symbols[0]
        .fields
        .insert("Tolerance".into(), "1%".into());
    let (mut app, _dir) = app_with(sheet);
    assert!(!shows(&app, r1));

    press_eye(&mut app, r1, true);
    assert!(shows(&app, r1));
    app.update_selection_info();
    let key = format!("{}Tolerance", signex_engine::info_keys::PARAM_SHOWN_PREFIX);
    let info = &app.document_view.panel_ctx.selection_info;
    assert!(info.iter().any(|(k, _)| *k == key), "{info:?}");

    let placed = doc(&app).symbols[0].field_texts[0].clone();
    press_eye(&mut app, r1, false);
    assert!(!shows(&app, r1));
    let hidden = &doc(&app).symbols[0].field_texts[0];
    assert_eq!(
        hidden.text.position, placed.text.position,
        "keeps its place"
    );
    assert_eq!(hidden.uuid, placed.uuid);
}
