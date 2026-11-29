//! #2576: the Layer Stack manager's Via types table through
//! `Signex::update`: storing a type read from the vias, setting a stored
//! type's IPC-4761 protection (its vias follow) and removing it are each
//! one board undo step; the Via panel's link opens the table.

use std::path::{Path, PathBuf};

use signex_engine::pcb::via_types::VIA_PLATING_MM;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_via_protection::{Ipc4761, ViaProtection};
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex, TabKind};
use crate::dock::DockMessage;
use crate::panels::layer_stack::{StackSubTab, ViaTypesMsg};
use crate::panels::pcb_primitive_properties::{PcbPrimitiveMsg, ViaMsg};
use crate::panels::{LayerStackMsg, PanelMsg};

/// Two copper layers and two through vias of one size.
fn board() -> PcbBoard {
    let via = |n: u128, x: f64| {
        serde_json::json!({
            "uuid": Uuid::from_u128(n), "position": {"x": x, "y": 0.0},
            "diameter": 0.6, "drill": 0.3,
            "layers": ["TopCopper", "BottomCopper"], "net": 0
        })
    };
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "thickness": 1.6,
        "layers": [
            {"id": 0, "name": "TopCopper", "layer_type": "signal"},
            {"id": 31, "name": "BottomCopper", "layer_type": "signal"}
        ],
        "vias": [via(10, 1.0), via(11, 2.0)],
    }))
    .unwrap()
}

fn app_with(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    (app, path)
}

fn send(app: &mut Signex, msg: ViaTypesMsg) {
    let msg = PanelMsg::LayerStack(LayerStackMsg::ViaTypes(msg));
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

fn board_of<'a>(app: &'a Signex, path: &Path) -> &'a PcbBoard {
    app.document_state.pcb_board(path).expect("board")
}

/// The board as text, to compare whole boards.
fn snapshot(app: &Signex, path: &Path) -> String {
    serde_json::to_string(board_of(app, path)).unwrap()
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

#[test]
fn storing_protecting_and_removing_a_via_type_are_one_step_each() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    let before = snapshot(&app, &path);
    let rows = super::via_type_rows(&app.ui_state.i18n, board_of(&app, &path), VIA_PLATING_MM);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(!rows[0].stored && rows[0].classes.is_empty());
    let key = rows[0].key;

    send(
        &mut app,
        ViaTypesMsg::Stored {
            board: path.clone(),
            key,
        },
    );
    let stored = snapshot(&app, &path);
    let board = board_of(&app, &path);
    let types = &board.stackup.as_ref().expect("a stored stack").via_types;
    assert_eq!(types.len(), 1);
    let rows = super::via_type_rows(&app.ui_state.i18n, board, VIA_PLATING_MM);
    assert!(rows[0].stored && !rows[0].classes.is_empty(), "{rows:?}");

    send(
        &mut app,
        ViaTypesMsg::ProtectionPicked {
            board: path.clone(),
            key,
            class: Ipc4761::VIB,
        },
    );
    let protected = board_of(&app, &path);
    let stack_type = &protected.stackup.as_ref().unwrap().via_types[0];
    assert_eq!(stack_type.protection.class(), Ipc4761::VIB);
    for via in &protected.vias {
        assert_eq!(
            ViaProtection::of_via(via).class(),
            Ipc4761::VIB,
            "the vias follow"
        );
    }
    undo(&mut app);
    assert_eq!(
        snapshot(&app, &path),
        stored,
        "one step: the type and its vias"
    );

    let key =
        super::via_type_rows(&app.ui_state.i18n, board_of(&app, &path), VIA_PLATING_MM)[0].key;
    send(
        &mut app,
        ViaTypesMsg::Removed {
            board: path.clone(),
            key,
        },
    );
    assert_eq!(
        snapshot(&app, &path),
        before,
        "removed: the board as it was"
    );
    undo(&mut app);
    assert_eq!(snapshot(&app, &path), stored);
    undo(&mut app);
    assert_eq!(snapshot(&app, &path), before);
}

#[test]
fn the_via_panel_link_opens_the_via_types_sub_tab() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    let msg = PanelMsg::PcbPrimitive(PcbPrimitiveMsg::Via(ViaMsg::ViaTypesOpened));
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
    let docs = &app.document_state;
    let tab = &docs.tabs[docs.active_tab];
    assert!(matches!(tab.kind, TabKind::LayerStack));
    assert_eq!(tab.path, path);
    let panel = &app.interaction_state.pcb_layer_stack;
    assert!(matches!(panel.sub_tab, StackSubTab::Drills));
}
