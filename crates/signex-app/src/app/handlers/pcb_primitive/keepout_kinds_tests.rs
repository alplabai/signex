//! #4414 review: the Keeps Out boxes of a mixed keepout selection share
//! each kind on its own, so a kind ticked on all of them shows ticked and
//! can be cleared again while another kind still differs.

use std::path::Path;

use pcb_geom::{ItemRef, PickKind};
use serde_json::json;
use signex_types::pcb::PcbBoard;
use signex_types::zone_keepout::SharedKeepoutKinds;
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::panels::pcb_primitive_properties::{PcbPrimitiveFacts, PrimitiveTarget};
use crate::panels::{PanelMsg, PcbPrimitiveMsg};

const VIAS_ONLY: Uuid = Uuid::from_u128(0x71);
const TRACKS_ONLY: Uuid = Uuid::from_u128(0x72);

/// Two keepouts on the top copper: one keeps out vias only, one tracks
/// only.
fn board() -> PcbBoard {
    let keepout = |uuid: Uuid, x: f64, forbids: serde_json::Value| {
        json!({"uuid": uuid, "layer": "TopCopper", "fill_type": "keepout",
               "keepout_forbids": forbids,
               "outline": [{"x": x, "y": 0.0}, {"x": x + 5.0, "y": 0.0},
                           {"x": x, "y": 5.0}]})
    };
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "layers": [
            {"id": 0, "name": "TopCopper", "layer_type": "signal"},
            {"id": 31, "name": "BottomCopper", "layer_type": "signal"}
        ],
        "zones": [
            keepout(VIAS_ONLY, 0.0, json!({"no_vias": true})),
            keepout(TRACKS_ONLY, 10.0, json!({"no_routing": true}))
        ]
    }))
    .unwrap()
}

fn items() -> Vec<ItemRef> {
    [VIAS_ONLY, TRACKS_ONLY]
        .into_iter()
        .map(|zone| ItemRef::Zone {
            zone,
            kind: PickKind::Keepouts,
        })
        .collect()
}

/// The Keeps Out kinds the area panel shows for both keepouts.
fn shown(app: &mut Signex, path: &Path) -> SharedKeepoutKinds {
    app.select_pcb_items(&items());
    let board = app.document_state.pcb_board(path).expect("board").clone();
    match app.pcb_primitive_facts(path, &board) {
        Some(PcbPrimitiveFacts::Zone(facts)) => facts.keepout_kinds.expect("keepouts"),
        other => panic!("the area panel shows: {other:?}"),
    }
}

/// A click on the Keeps Out box `name`, as the panel sends it.
fn toggle(app: &mut Signex, path: &Path, name: &'static str, on: bool) {
    let target = PrimitiveTarget {
        board: path.to_path_buf(),
        items: items(),
    };
    let msg = PcbPrimitiveMsg::KeepoutKindToggled { target, name, on };
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(
        msg,
    ))));
}

fn forbids(app: &Signex, path: &Path, zone: Uuid) -> Vec<&'static str> {
    let board = app.document_state.pcb_board(path).expect("board");
    let zone = board.zones.iter().find(|z| z.uuid == zone).expect("zone");
    signex_types::zone_keepout::keepout_kind_names(zone.keepout_kinds())
}

#[test]
fn a_kind_ticked_on_a_mixed_pair_shows_ticked_and_clears_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());

    let before = shown(&mut app, &path);
    assert_eq!(before.kind("vias"), None, "the pair differs in vias");
    assert_eq!(before.kind("routing"), None, "and in tracks");
    assert_eq!(before.kind("pours"), Some(false), "neither keeps pours out");

    // An unticked box sends `on: true`: vias on both.
    toggle(&mut app, &path, "vias", true);
    assert_eq!(forbids(&app, &path, VIAS_ONLY), ["vias"]);
    assert_eq!(forbids(&app, &path, TRACKS_ONLY), ["routing", "vias"]);
    let ticked = shown(&mut app, &path);
    assert_eq!(
        ticked.kind("vias"),
        Some(true),
        "ticked while tracks differ"
    );
    assert_eq!(ticked.kind("routing"), None);

    // The vias-only keepout keeps something else out once tracks are on
    // both, so the ticked box's click (`on: false`) clears vias on both.
    toggle(&mut app, &path, "routing", true);
    toggle(&mut app, &path, "vias", false);
    assert_eq!(forbids(&app, &path, VIAS_ONLY), ["routing"]);
    assert_eq!(forbids(&app, &path, TRACKS_ONLY), ["routing"]);
    let cleared = shown(&mut app, &path);
    assert_eq!(cleared.kind("vias"), Some(false));
    assert_eq!(cleared.kind("routing"), Some(true));
}
