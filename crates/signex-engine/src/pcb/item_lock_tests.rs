//! #2582: arcs, strings, dimensions, drawings and copper areas take a lock
//! as tracks and vias do (#2407): a locked one refuses a move, a delete and
//! every edit but its unlock, and the unlock is the lock's undo. A pour's
//! fill state is not locked: Unfill and Repour still reach it, while Shelve
//! all and Slice leave it out. A locked radial dimension stays put.

use std::collections::BTreeSet;

use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use uuid::Uuid;

use super::*;
use crate::pcb::draw::{new_arc, new_radial_dimension, place_item};
use crate::pcb::item_move::move_items;
use crate::pcb::placement::{self, PlacementRefusal};
use crate::pcb::pour_edit;
use crate::pcb::primitive_edit::{
    ArcEdit, DimensionEdit, GraphicEdit, PrimitiveEditRefusal, TextEdit, ZoneEdit,
    arc_edit_command, dimension_edit_command, graphic_edit_command, text_edit_command,
    zone_edit_command,
};
use crate::pcb::{BoardCommand, BoardCommandError, BoardEngine, BoardItem, BoardItemId};

const POUR: Uuid = Uuid::from_u128(0x301);
const TEXT: Uuid = Uuid::from_u128(0x401);
const ARC: Uuid = Uuid::from_u128(0x501);
const DIMENSION: Uuid = Uuid::from_u128(0x601);
const DRAWING: Uuid = Uuid::from_u128(0x701);

const KINDS: [BoardItemId; 5] = [
    BoardItemId::Zone(POUR),
    BoardItemId::Text(TEXT),
    BoardItemId::Arc(ARC),
    BoardItemId::Dimension(DIMENSION),
    BoardItemId::Graphic(DRAWING),
];

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A pour, a string, an overlay arc, a dimension and a line drawing.
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 1, "name": "GND"}],
        "zones": [{"uuid": POUR, "net": 1, "net_name": "GND", "layer": "TopCopper",
                   "fill_type": "pour",
                   "outline": [{"x": 30.0, "y": 0.0}, {"x": 40.0, "y": 0.0},
                               {"x": 40.0, "y": 10.0}, {"x": 30.0, "y": 10.0}]}],
        "texts": [{"uuid": TEXT, "text": "rev A", "position": {"x": 50.0, "y": 0.0},
                   "layer": "TopSilkscreen", "font_size": 1.0}],
        "graphics": [{"uuid": DRAWING, "graphic_type": "line", "layer": "TopSilkscreen",
                      "width": 0.1, "start": {"x": 0.0, "y": 40.0},
                      "end": {"x": 5.0, "y": 40.0}}],
        "free": {
            "arcs": [{"uuid": ARC, "start": {"x": 60.0, "y": 0.0},
                      "mid": {"x": 62.0, "y": 2.0}, "end": {"x": 64.0, "y": 0.0},
                      "width": 0.2, "layer": "TopSilkscreen"}],
            "dimensions": [{"uuid": DIMENSION, "start": {"x": 0.0, "y": 20.0},
                            "end": {"x": 10.0, "y": 20.0}, "offset": 2.0,
                            "layer": "TopSilkscreen", "line_width": 0.1,
                            "text_height": 1.0, "precision": 2}]
        }
    }))
    .unwrap()
}

/// Lock or unlock `id`; the command that undoes it.
fn set_lock(b: &mut PcbBoard, id: BoardItemId, on: bool) -> BoardCommand {
    BoardCommand::SetItemsLocked {
        items: vec![(id, on)],
    }
    .apply(b)
    .unwrap()
    .inverse
}

#[test]
fn each_kind_takes_a_lock_and_refuses_a_move_and_a_delete_until_unlocked() {
    for id in KINDS {
        let mut b = board();
        let ids = BTreeSet::from([id]);
        let step = p(1.0, 0.0);
        // Built while the item is free: the engine itself refuses it once
        // the item is locked.
        let moved = move_items(&b, &ids, step).unwrap();
        assert!(!is_locked(&b, id));
        let undo = set_lock(&mut b, id, true);
        assert!(is_locked(&b, id), "{id:?} locks");
        assert_eq!(locked_names(&b, [id]).len(), 1);
        for command in moved {
            assert_eq!(
                command.apply(&mut b.clone()),
                Err(BoardCommandError::ItemLocked(id)),
                "{id:?}"
            );
        }
        assert!(matches!(
            move_items(&b, &ids, step),
            Err(PlacementRefusal::Locked(_))
        ));
        assert!(matches!(
            placement::delete_commands(&b, vec![id]),
            Err(PlacementRefusal::Locked(_))
        ));

        undo.apply(&mut b).unwrap();
        assert!(!is_locked(&b, id), "the unlock is the undo");
        assert!(move_items(&b, &ids, step).is_ok());
        assert!(placement::delete_commands(&b, vec![id]).is_ok());
    }
}

#[test]
fn a_locked_item_refuses_its_panel_edits_and_takes_its_unlock() {
    let mut b = board();
    for id in KINDS {
        set_lock(&mut b, id, true);
    }
    let locked = Err(PrimitiveEditRefusal::ItemLocked);
    assert_eq!(arc_edit_command(&b, &[ARC], ArcEdit::Width(0.3)), locked);
    assert_eq!(
        text_edit_command(&b, &[TEXT], &TextEdit::Height(2.0)),
        locked
    );
    assert_eq!(
        dimension_edit_command(&b, &[DIMENSION], DimensionEdit::Offset(3.0)),
        locked
    );
    assert_eq!(
        graphic_edit_command(&b, &[DRAWING], &GraphicEdit::Width(0.3)),
        locked
    );
    assert_eq!(
        zone_edit_command(&b, &[POUR], ZoneEdit::Clearance(0.3)),
        locked
    );
    // A replace that only clears the lock passes, as the header lock does.
    let mut unlocked = b.texts[0].clone();
    unlocked.locked = false;
    BoardCommand::ReplaceItems {
        items: vec![BoardItem::Text(unlocked)],
    }
    .apply(&mut b)
    .unwrap();
    assert!(!is_locked(&b, BoardItemId::Text(TEXT)));
}

#[test]
fn a_footprint_or_free_pad_has_no_lock_of_its_own() {
    assert!(!takes_lock(BoardItemId::FreePad(Uuid::from_u128(9))));
    assert!(!takes_lock(BoardItemId::Footprint(Uuid::from_u128(9))));
    assert!(KINDS.into_iter().all(takes_lock));
}

#[test]
fn a_locked_pour_is_unfilled_and_repoured_but_left_out_of_shelve_all_and_slice() {
    let mut b = board();
    set_lock(&mut b, BoardItemId::Zone(POUR), true);
    zone_edit_command(&b, &[POUR], ZoneEdit::Unfilled(true))
        .unwrap()
        .expect("the pour unfills")
        .apply(&mut b)
        .unwrap();
    assert!(b.zones[0].unfilled && b.zones[0].locked);
    pour_edit::refill_pours(&b, None)
        .expect("Repour fills it")
        .apply(&mut b)
        .unwrap();
    assert!(!b.zones[0].unfilled);

    assert!(pour_edit::shelve_all_pours(&b, true).is_none());
    let mut n = 0;
    let mut new_id = || {
        n += 1;
        Uuid::from_u128(0x900 + n)
    };
    let (a, z) = (p(35.0, -1.0), p(35.0, 11.0));
    assert!(pour_edit::slice_pours(&b, CopperLayer::Top, a, z, &mut new_id).is_empty());

    set_lock(&mut b, BoardItemId::Zone(POUR), false);
    assert!(pour_edit::shelve_all_pours(&b, true).is_some());
    assert!(!pour_edit::slice_pours(&b, CopperLayer::Top, a, z, &mut new_id).is_empty());
}

#[test]
fn a_locked_radial_dimension_stays_when_its_arc_moves() {
    let board: PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": Uuid::from_u128(1) })).unwrap();
    let mut engine = BoardEngine::new(board, 1);
    let overlay = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);
    let points = (p(5.0, 0.0), p(7.0, 2.0), p(9.0, 0.0));
    let arc = new_arc(engine.board(), Uuid::from_u128(0x20), points, overlay, 0.2).unwrap();
    engine.execute(place_item(BoardItem::Arc(arc))).unwrap();
    let id = Uuid::from_u128(0x41);
    let d = new_radial_dimension(engine.board(), id, p(7.0, 2.5), overlay).unwrap();
    engine.execute(place_item(BoardItem::Dimension(d))).unwrap();
    engine
        .execute(BoardCommand::SetItemsLocked {
            items: vec![(BoardItemId::Dimension(id), true)],
        })
        .unwrap();
    let before = engine.board().free.dimensions[0].clone();
    let mut moved = engine.board().free.arcs[0].clone();
    (moved.start, moved.mid, moved.end) = (p(14.0, 0.0), p(17.0, 3.0), p(20.0, 0.0));
    engine
        .execute(BoardCommand::ReplaceItems {
            items: vec![BoardItem::Arc(moved)],
        })
        .expect("the arc moves; its locked dimension stays");
    assert_eq!(engine.board().free.dimensions[0], before);
}
