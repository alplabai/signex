//! #3499: the dialog's preview lists, per copper layer, the via and pad
//! rings OK would change, for the scope and kinds picked, before anything
//! changes; Restore's preview counts the removed rings it would put back.

use std::collections::BTreeSet;

use pcb_geom::ItemRef;
use serde_json::json;
use signex_engine::pcb::BoardEngine;
use signex_engine::pcb::board_tools::{PadShapeKinds, PadShapeScope, remove_unused_pad_shapes};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use uuid::Uuid;

use super::{PreviewRow, counts, net_choices, rows, selected_nets, selection_ids, totals};
use crate::app::board_pad_shapes::{PadShapesMode, PadShapesScopeChoice, PadShapesState};

const INNER_1: &str = "Inner1Copper";
const INNER_2: &str = "Inner2Copper";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn inner(n: u8) -> CopperLayer {
    CopperLayer::Inner(InnerCopper::new(n).expect("an inner layer"))
}

fn via(n: u128, x: f64, net: u32) -> serde_json::Value {
    json!({"uuid": id(n), "position": {"x": x, "y": 0.0}, "diameter": 0.6, "drill": 0.3,
           "layers": ["TopCopper", "BottomCopper"], "net": net})
}

/// Four copper layers. Via 20 (SIG) touches nothing inside; via 30 (SIG)
/// has a track on Inner 1; via 40 (GND) nothing; part 50 has a PWR
/// through-hole pad that nothing touches.
pub(in crate::app::board_pad_shapes) fn board() -> PcbBoard {
    let layer = |id: u8, name: &str| json!({"id": id, "name": name, "layer_type": "signal"});
    serde_json::from_value(json!({
        "uuid": id(1000),
        "layers": [layer(0, "TopCopper"), layer(1, INNER_1), layer(2, INNER_2),
                   layer(31, "BottomCopper")],
        "nets": [{"number": 1, "name": "GND"}, {"number": 2, "name": "SIG"},
                 {"number": 3, "name": "PWR"}],
        "vias": [via(20, 0.0, 2), via(30, 20.0, 2), via(40, 40.0, 1)],
        "segments": [{"uuid": id(31), "start": {"x": 20.0, "y": 0.0},
                      "end": {"x": 25.0, "y": 0.0}, "width": 0.25, "layer": INNER_1,
                      "net": 2}],
        "footprints": [{"uuid": id(50), "reference": "J1", "position": {"x": 60.0, "y": 0.0},
                        "layer": "TopCopper",
                        "pads": [{"uuid": id(51), "number": "1", "pad_type": "thru",
                                  "shape": "circle", "position": {"x": 0.0, "y": 0.0},
                                  "size": {"x": 1.6, "y": 1.6}, "drill": {"diameter": 0.8},
                                  "layers": ["TopCopper", "BottomCopper"],
                                  "net": {"number": 3, "name": "PWR"}}]}]
    }))
    .expect("a board")
}

fn state(board: &PcbBoard, mode: PadShapesMode) -> PadShapesState {
    let mut s = PadShapesState {
        mode,
        board: "b.snxpcb".into(),
        board_name: "b.snxpcb".into(),
        scope: PadShapesScopeChoice::WholeBoard,
        kinds: PadShapeKinds::Both,
        include_outer: false,
        selection: BTreeSet::new(),
        nets: net_choices(board),
        chosen_nets: BTreeSet::new(),
        copper: board.copper_order(),
        layers: BTreeSet::new(),
        preview: Vec::new(),
        revision: 1,
        problem: None,
    };
    s.preview = counts(board, &s);
    s
}

fn repreview(board: &PcbBoard, s: &mut PadShapesState) {
    s.preview = counts(board, s);
}

#[test]
fn the_preview_counts_each_inner_layer_by_vias_and_pads() {
    let b = board();
    let s = state(&b, PadShapesMode::Remove);
    assert_eq!(
        rows(&s),
        [
            PreviewRow {
                layer: inner(1),
                vias: 2,
                pads: 1
            },
            PreviewRow {
                layer: inner(2),
                vias: 3,
                pads: 1
            },
        ],
        "via 30's track keeps its Inner 1 ring"
    );
    assert_eq!(totals(&s), (5, 2));
    assert!(s.can_execute());
    assert!(
        b.vias.iter().all(|v| v.removed_rings.is_empty()),
        "nothing changed"
    );
}

#[test]
fn the_kinds_the_outer_layers_and_the_scope_narrow_the_preview() {
    let b = board();
    let mut s = state(&b, PadShapesMode::Remove);
    s.kinds = PadShapeKinds::Pads;
    repreview(&b, &mut s);
    assert_eq!(totals(&s), (0, 2), "pads only");
    s.kinds = PadShapeKinds::Vias;
    s.include_outer = true;
    repreview(&b, &mut s);
    let top = rows(&s).into_iter().find(|r| r.layer == CopperLayer::Top);
    assert_eq!(
        top.map(|r| (r.vias, r.pads)),
        Some((3, 0)),
        "outer rings of vias"
    );
    s.include_outer = false;
    s.scope = PadShapesScopeChoice::Nets;
    repreview(&b, &mut s);
    assert!(s.preview.is_empty(), "no net ticked");
    assert!(!s.can_execute());
    s.chosen_nets.insert(1);
    repreview(&b, &mut s);
    assert_eq!(totals(&s), (2, 0), "via 40 on GND, both inner layers");
    s.scope = PadShapesScopeChoice::Selection;
    s.selection = selection_ids(&[ItemRef::Via(id(30))]);
    repreview(&b, &mut s);
    assert_eq!(totals(&s), (1, 0), "via 30, Inner 2 only");
}

#[test]
fn restore_previews_the_removed_rings_it_puts_back() {
    let mut engine = BoardEngine::new(board(), 1);
    let scope = PadShapeScope::default();
    let edit = remove_unused_pad_shapes(engine.board(), &scope, false).expect("removes");
    engine.execute_batch(edit.commands).expect("applies");
    let b = engine.board();
    let mut s = state(b, PadShapesMode::Restore);
    assert_eq!(totals(&s), (5, 2), "every removed ring");
    s.layers.insert(inner(1));
    repreview(b, &mut s);
    assert_eq!(totals(&s), (2, 1), "Inner 1 only");
    let fresh = board();
    let nothing = state(&fresh, PadShapesMode::Restore);
    assert!(nothing.preview.is_empty(), "no ring removed yet");
}

#[test]
fn the_selection_names_vias_pads_and_footprints_and_ticks_their_nets() {
    let b = board();
    let items = [
        ItemRef::Via(id(20)),
        ItemRef::Pad {
            footprint: id(50),
            pad: id(51),
        },
        ItemRef::Track(id(31)),
    ];
    assert_eq!(selection_ids(&items), BTreeSet::from([id(20), id(51)]));
    assert_eq!(selected_nets(&b, &items), BTreeSet::from([2, 3]));
    let choices = net_choices(&b);
    let names: Vec<&str> = choices.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["GND", "PWR", "SIG"]);
}
