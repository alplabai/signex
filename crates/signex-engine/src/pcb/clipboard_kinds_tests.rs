//! #3508: copy, cut and paste carry areas, board strings, free arcs, pads
//! and dimensions, and drawings as they carry tracks and vias.

use signex_types::format::SnxPcb;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::LinearDimension;
use uuid::Uuid;

// `cloned`, `shift_item` and `item_anchors` come with the clipboard's own.
use super::*;
use crate::pcb::BoardEngine;
use crate::pcb::dimension_refit::circle_by_id;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

const TRACK: u128 = 20;
const VIA: u128 = 30;
const POUR: u128 = 40;
const TEXT: u128 = 50;
const DRAWING: u128 = 60;
const PAD: u128 = 70;
const ARC: u128 = 80;
const DIMENSION: u128 = 90;

/// On a 1 mm grid: a GND track and a VCC via, a GND pour over
/// (30, 30)..(40, 40) on the top copper, a string and a line on the top
/// silkscreen, a GND free pad, a VCC arc about (42, 10) and a radial
/// dimension measuring it.
fn board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": id(1),
        "setup": {"grid_size": 1.0},
        "nets": [{"number": 1, "name": "GND"}, {"number": 2, "name": "VCC"}],
        "segments": [{
            "uuid": id(TRACK), "start": {"x": 10.0, "y": 10.0}, "end": {"x": 20.0, "y": 10.0},
            "width": 0.25, "layer": "TopCopper", "net": 1
        }],
        "vias": [{"uuid": id(VIA), "position": {"x": 20.0, "y": 14.0}, "diameter": 0.6, "net": 2}],
        "zones": [{
            "uuid": id(POUR), "net": 1, "net_name": "GND", "layer": "TopCopper",
            "outline": [{"x": 30.0, "y": 30.0}, {"x": 40.0, "y": 30.0},
                        {"x": 40.0, "y": 40.0}, {"x": 30.0, "y": 40.0}],
            "fill_type": "pour", "clearance": 0.5
        }],
        "texts": [{
            "uuid": id(TEXT), "text": "REV A", "position": {"x": 32.0, "y": 20.0},
            "layer": "TopSilkscreen", "font_size": 1.0
        }],
        "graphics": [{
            "uuid": id(DRAWING), "graphic_type": "line", "layer": "TopSilkscreen",
            "width": 0.15, "start": {"x": 30.0, "y": 22.0}, "end": {"x": 40.0, "y": 22.0}
        }],
        "free": {
            "pads": [{
                "uuid": id(PAD), "number": "7", "pad_type": "smd", "shape": "rect",
                "position": {"x": 24.0, "y": 24.0}, "size": {"x": 1.0, "y": 1.0},
                "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "GND"}
            }],
            "arcs": [{
                "uuid": id(ARC), "start": {"x": 40.0, "y": 10.0}, "mid": {"x": 42.0, "y": 12.0},
                "end": {"x": 44.0, "y": 10.0}, "width": 0.25, "layer": "TopCopper", "net": 2
            }]
        }
    }))
    .unwrap();
    let circle = circle_by_id(&board, id(ARC)).expect("the arc is a circle");
    let dimension = LinearDimension::radial(id(DIMENSION), &circle, Point::new(50.0, 10.0));
    board.free.dimensions.push(dimension);
    board
}

fn ids_from(start: u128) -> impl FnMut() -> Uuid {
    let mut next = start;
    move || {
        next += 1;
        id(next)
    }
}

fn keep(_: &str) -> Option<String> {
    None
}

fn json(board: &PcbBoard) -> String {
    serde_json::to_string(board).unwrap()
}

/// The kinds this issue adds, by their ids on [`board`].
fn new_kinds() -> [BoardItemId; 6] {
    [
        BoardItemId::Zone(id(POUR)),
        BoardItemId::Text(id(TEXT)),
        BoardItemId::Graphic(id(DRAWING)),
        BoardItemId::FreePad(id(PAD)),
        BoardItemId::Arc(id(ARC)),
        BoardItemId::Dimension(id(DIMENSION)),
    ]
}

/// The item `id` of `board` moved by `by` and renamed `uuid`.
fn moved_copy(board: &PcbBoard, id: BoardItemId, by: Point, uuid: Uuid) -> BoardItem {
    let mut item = cloned(board, id).expect("on the board");
    shift_item(&mut item, by);
    match &mut item {
        BoardItem::Zone(x) => x.uuid = uuid,
        BoardItem::Text(x) => x.uuid = uuid,
        BoardItem::Graphic(x) => x.uuid = uuid,
        BoardItem::FreePad(x) => x.uuid = uuid,
        BoardItem::Arc(x) => x.uuid = uuid,
        BoardItem::Dimension(x) => x.uuid = uuid,
        BoardItem::Footprint(x) => x.uuid = uuid,
        BoardItem::Segment(x) => x.uuid = uuid,
        BoardItem::Via(x) => x.uuid = uuid,
    }
    item
}

#[test]
fn each_kind_pastes_equal_at_the_new_place_with_a_new_id_layer_and_net() {
    let source = board();
    for kind in new_kinds() {
        let copy = BoardClipboard::copy(&source, &[kind], 1.0)
            .unwrap()
            .unwrap_or_else(|| panic!("{kind:?} is carried"));
        assert_eq!(copy.len(), 1, "{kind:?}");
        let at = Point::new(70.0, 60.0);
        let (command, added) = copy
            .paste_command(&source, at, &mut ids_from(100), &mut keep)
            .expect("the paste is built");
        let new = id(101);
        assert_eq!(added.len(), 1, "{kind:?}");
        assert_eq!(added[0].uuid(), new, "{kind:?} takes a new id");
        assert_ne!(added[0], kind);

        let by = Point::new(at.x - copy.origin().x, at.y - copy.origin().y);
        let mut expected = moved_copy(&source, kind, by, new);
        // Pasted without its arc, the dimension measures nothing (#2507).
        if let BoardItem::Dimension(d) = &mut expected {
            d.measures = None;
        }
        let BoardCommand::AddItems { items } = &command else {
            panic!("a paste adds items");
        };
        assert_eq!(
            items.as_slice(),
            std::slice::from_ref(&expected),
            "{kind:?}"
        );

        let before = json(&source);
        let mut engine = BoardEngine::new(source.clone(), 1);
        engine.execute(command).expect("the paste applies");
        assert_eq!(
            cloned(engine.board(), added[0]),
            Some(expected),
            "{kind:?} lands as built, keeping its layer and net"
        );
        assert!(cloned(engine.board(), kind).is_some(), "the source stays");
        engine.undo().expect("undo").expect("a step");
        assert_eq!(json(engine.board()), before, "{kind:?}: one undo");
    }
}

#[test]
fn copper_and_areas_keep_their_net_only_where_the_target_has_it() {
    let source = board();
    let copy = BoardClipboard::copy(&source, &new_kinds(), 1.0)
        .unwrap()
        .unwrap();
    let mut target = board();
    // GND is net 7 here and VCC does not exist.
    target.nets =
        serde_json::from_value(serde_json::json!([{"number": 7, "name": "GND"}])).unwrap();
    let (BoardCommand::AddItems { items }, _) = copy
        .paste_command(&target, Point::new(0.0, 0.0), &mut ids_from(100), &mut keep)
        .expect("the paste is built")
    else {
        panic!("a paste adds items");
    };
    for item in &items {
        match item {
            BoardItem::Zone(zone) => assert_eq!((zone.net, zone.net_name.as_str()), (7, "GND")),
            BoardItem::FreePad(pad) => {
                let net = pad.net.as_ref().expect("GND is kept");
                assert_eq!((net.number, net.name.as_str()), (7, "GND"));
                assert_eq!(pad.number, "7", "a free pad keeps its number");
            }
            BoardItem::Arc(arc) => assert_eq!(arc.net, 0, "VCC is gone"),
            _ => {}
        }
    }

    target.nets.clear();
    let (BoardCommand::AddItems { items }, _) = copy
        .paste_command(&target, Point::new(0.0, 0.0), &mut ids_from(100), &mut keep)
        .expect("the paste is built")
    else {
        panic!("a paste adds items");
    };
    let zone = items.iter().find_map(|item| match item {
        BoardItem::Zone(zone) => Some(zone),
        _ => None,
    });
    let zone = zone.expect("the pour is pasted");
    assert_eq!((zone.net, zone.net_name.as_str()), (0, ""));
}

#[test]
fn cut_and_paste_moves_the_items() {
    let source = board();
    let items = [BoardItemId::Zone(id(POUR)), BoardItemId::Text(id(TEXT))];
    let copy = BoardClipboard::copy(&source, &items, 1.0).unwrap().unwrap();
    let mut engine = BoardEngine::new(source.clone(), 1);
    engine
        .execute(BoardCommand::DeleteItems {
            items: items.to_vec(),
        })
        .expect("the cut applies");
    let at = Point::new(copy.origin().x + 30.0, copy.origin().y + 20.0);
    let (command, added) = copy
        .paste_command(engine.board(), at, &mut ids_from(100), &mut keep)
        .expect("the paste is built");
    engine.execute(command).expect("the paste applies");
    let board = engine.board();
    assert_eq!(
        (board.zones.len(), board.texts.len()),
        (1, 1),
        "moved, not copied"
    );
    assert_eq!(
        board.zones[0].outline[0],
        Point::new(60.0, 50.0),
        "the pour moved by the paste's offset"
    );
    assert_eq!(board.texts[0].position, Point::new(62.0, 40.0));
    assert_eq!(board.zones[0].uuid, added[0].uuid());
    assert_eq!(board.texts[0].uuid, added[1].uuid());
}

#[test]
fn a_mixed_selection_round_trips_in_one_undo_step() {
    let source = board();
    let mixed = [
        BoardItemId::Segment(id(TRACK)),
        BoardItemId::Via(id(VIA)),
        BoardItemId::Zone(id(POUR)),
        BoardItemId::Text(id(TEXT)),
    ];
    let copy = BoardClipboard::copy(&source, &mixed, 1.0).unwrap().unwrap();
    assert_eq!(copy.len(), 4);
    let by = Point::new(0.0, 50.0);
    let at = Point::new(copy.origin().x + by.x, copy.origin().y + by.y);
    let (command, added) = copy
        .paste_command(&source, at, &mut ids_from(100), &mut keep)
        .expect("the paste is built");
    let before = json(&source);
    let mut engine = BoardEngine::new(source.clone(), 1);
    engine.execute(command).expect("the paste applies");
    for (kind, new) in mixed.iter().zip(&added) {
        let expected = moved_copy(&source, *kind, by, new.uuid());
        assert_eq!(cloned(engine.board(), *new), Some(expected), "{kind:?}");
    }
    engine.undo().expect("undo").expect("a step");
    assert_eq!(json(engine.board()), before, "one undo takes the mix back");
    engine.redo().expect("redo").expect("a step");
    assert_eq!(engine.board().zones.len(), 2);
}

#[test]
fn pasted_items_survive_save_and_load() {
    let source = board();
    let mut every: Vec<BoardItemId> = new_kinds().to_vec();
    every.extend([BoardItemId::Segment(id(TRACK)), BoardItemId::Via(id(VIA))]);
    let copy = BoardClipboard::copy(&source, &every, 1.0).unwrap().unwrap();
    let at = Point::new(copy.origin().x + 40.0, copy.origin().y + 40.0);
    let (command, added) = copy
        .paste_command(&source, at, &mut ids_from(100), &mut keep)
        .expect("the paste is built");
    let mut engine = BoardEngine::new(source, 1);
    engine.execute(command).expect("the paste applies");
    let text = SnxPcb::new(engine.board().clone())
        .write_string()
        .expect("the board saves");
    let loaded = SnxPcb::parse(&text).expect("the board loads").board;
    for new in added {
        let saved = cloned(engine.board(), new).expect("pasted");
        let read = cloned(&loaded, new).unwrap_or_else(|| panic!("{new:?} is lost on load"));
        let keys = |item: &BoardItem| -> Vec<(i64, i64)> {
            item_anchors(item).iter().map(signex_net::pt_key).collect()
        };
        assert_eq!(keys(&read), keys(&saved), "{new:?} keeps its place");
        let layer_and_net = |item: &BoardItem| match item {
            BoardItem::Zone(z) => (z.layer.clone(), z.net),
            BoardItem::Text(t) => (t.layer.clone(), 0),
            BoardItem::Graphic(g) => (g.layer.clone(), 0),
            BoardItem::FreePad(p) => (String::new(), p.net.as_ref().map_or(0, |n| n.number)),
            BoardItem::Arc(a) => (a.layer.clone(), a.net),
            BoardItem::Dimension(d) => (d.layer.clone(), 0),
            BoardItem::Segment(s) => (s.layer.clone(), s.net),
            BoardItem::Via(v) => (String::new(), v.net),
            BoardItem::Footprint(fp) => (fp.layer.clone(), 0),
        };
        assert_eq!(layer_and_net(&read), layer_and_net(&saved), "{new:?}");
    }
    let dimension = (loaded.free.dimensions.iter())
        .find(|d| d.uuid != id(DIMENSION))
        .expect("the pasted dimension");
    let pasted_arc = (loaded.free.arcs.iter())
        .find(|a| a.uuid != id(ARC))
        .expect("the pasted arc");
    assert_eq!(dimension.measures, Some(pasted_arc.uuid));
}

/// The fill is not copied: it is worked out from the board, so the pasted
/// pour is filled where it lands, as a moved pour is.
#[test]
fn a_pasted_pour_is_filled_where_it_lands() {
    let source = board();
    let copy = BoardClipboard::copy(&source, &[BoardItemId::Zone(id(POUR))], 1.0)
        .unwrap()
        .unwrap();
    let at = Point::new(copy.origin().x + 30.0, copy.origin().y);
    let (command, added) = copy
        .paste_command(&source, at, &mut ids_from(100), &mut keep)
        .expect("the paste is built");
    let mut engine = BoardEngine::new(source.clone(), 1);
    engine.execute(command).expect("the paste applies");
    let fills = pcb_geom::zone_fills(engine.board());
    let fill_of = |zone: Uuid| fills.iter().find(|fill| fill.zone == zone).cloned();
    let pasted = fill_of(added[0].uuid()).expect("the pasted pour is filled");
    let original = fill_of(id(POUR)).expect("the source pour is filled");
    assert!(
        (pasted.area_mm2() - 100.0).abs() < 1e-6,
        "{}",
        pasted.area_mm2()
    );
    assert_ne!(pasted.pieces, original.pieces, "not the source's copper");
    assert_eq!(pasted.net, 1);
}

#[test]
fn a_radial_dimension_measures_the_pasted_arc_or_nothing() {
    let source = board();
    let pair = [
        BoardItemId::Arc(id(ARC)),
        BoardItemId::Dimension(id(DIMENSION)),
    ];
    let copy = BoardClipboard::copy(&source, &pair, 1.0).unwrap().unwrap();
    let at = Point::new(copy.origin().x + 10.0, copy.origin().y + 10.0);
    let (command, added) = copy
        .paste_command(&source, at, &mut ids_from(100), &mut keep)
        .expect("the paste is built");
    let mut engine = BoardEngine::new(source.clone(), 1);
    engine.execute(command).expect("the paste applies");
    let Some(BoardItem::Dimension(dimension)) = cloned(engine.board(), added[1]) else {
        panic!("the dimension is pasted");
    };
    assert_eq!(dimension.measures, Some(added[0].uuid()));
    assert_eq!(dimension.start, Point::new(52.0, 20.0), "on the pasted arc");

    // Alone, it stays where it is pasted: the source arc does not pull it.
    let alone = [BoardItemId::Dimension(id(DIMENSION))];
    let copy = BoardClipboard::copy(&source, &alone, 1.0).unwrap().unwrap();
    let at = Point::new(copy.origin().x + 10.0, copy.origin().y + 10.0);
    let (command, added) = copy
        .paste_command(&source, at, &mut ids_from(200), &mut keep)
        .expect("the paste is built");
    let mut engine = BoardEngine::new(source.clone(), 1);
    engine.execute(command).expect("the paste applies");
    let Some(BoardItem::Dimension(dimension)) = cloned(engine.board(), added[0]) else {
        panic!("the dimension is pasted");
    };
    assert_eq!(dimension.measures, None);
    assert_eq!(dimension.start, Point::new(52.0, 20.0));
}

#[test]
fn a_duplicate_replay_sees_the_other_kinds_where_the_copy_would_land() {
    let source = board();
    for kind in new_kinds() {
        let copy = BoardClipboard::copy(&source, &[kind], 1.0)
            .unwrap()
            .unwrap();
        assert!(
            copy.lands_on_a_copy(&source, copy.origin()),
            "{kind:?} at its own place lands on itself"
        );
        let beside = Point::new(copy.origin().x + 5.0, copy.origin().y + 5.0);
        assert!(!copy.lands_on_a_copy(&source, beside), "{kind:?}");
    }
}

/// The distinct string or drawing at the place a Duplicate would land is
/// not a copy of it: the replay guard compares layer and text too.
#[test]
fn a_duplicate_replay_tells_distinct_items_at_one_place_apart() {
    let mut source = board();
    let text = BoardItemId::Text(id(TEXT));
    let copy = BoardClipboard::copy(&source, &[text], 1.0)
        .unwrap()
        .unwrap();
    let at = Point::new(copy.origin().x + 5.0, copy.origin().y + 5.0);
    let mut other = source.texts[0].clone();
    other.uuid = id(TEXT + 1);
    other.position = Point::new(37.0, 25.0);
    other.text = "REV B".into();
    source.texts.push(other);
    assert!(!copy.lands_on_a_copy(&source, at), "another string there");
    source.texts[1].text = "REV A".into();
    source.texts[1].layer = "BottomSilkscreen".into();
    assert!(!copy.lands_on_a_copy(&source, at), "on another layer");
    source.texts[1].layer = "TopSilkscreen".into();
    assert!(copy.lands_on_a_copy(&source, at), "the same string");

    let drawing = BoardItemId::Graphic(id(DRAWING));
    let copy = BoardClipboard::copy(&source, &[drawing], 1.0)
        .unwrap()
        .unwrap();
    let by = Point::new(5.0, 5.0);
    let at = Point::new(copy.origin().x + by.x, copy.origin().y + by.y);
    let BoardItem::Graphic(mut other) = moved_copy(&source, drawing, by, id(DRAWING + 1)) else {
        panic!("a drawing");
    };
    other.layer = "BottomSilkscreen".into();
    source.graphics.push(other);
    assert!(!copy.lands_on_a_copy(&source, at), "on another layer");
    source.graphics[1].layer = "TopSilkscreen".into();
    assert!(copy.lands_on_a_copy(&source, at), "the same drawing");
}

/// The inner copper layer only [`four_layer_board`] has.
const INNER: &str = "Inner1Copper";

/// [`board`] with four copper layers and each item on [`INNER`]; the via
/// is a blind one from the top.
fn four_layer_board() -> PcbBoard {
    let mut board = board();
    board.layers = serde_json::from_value(serde_json::json!([
        {"id": 0, "name": "TopCopper", "layer_type": "signal"},
        {"id": 1, "name": INNER, "layer_type": "signal"},
        {"id": 2, "name": "Inner2Copper", "layer_type": "signal"},
        {"id": 31, "name": "BottomCopper", "layer_type": "signal"}
    ]))
    .unwrap();
    let inner = || INNER.to_owned();
    board.segments[0].layer = inner();
    board.vias[0].layers = vec!["TopCopper".into(), inner()];
    board.zones[0].layer = inner();
    board.texts[0].layer = inner();
    board.graphics[0].layer = inner();
    board.free.pads[0].layers = vec![inner()];
    board.free.arcs[0].layer = inner();
    board.free.dimensions[0].layer = inner();
    board
}

/// Pasted onto a board without its layer, an item would be saved on a
/// layer nothing shows: the paste is refused, naming the layer. On a board
/// with the layer it pastes as before.
#[test]
fn a_paste_onto_a_board_without_the_items_layer_is_refused() {
    let source = four_layer_board();
    let two_layers = board();
    let mut kinds = new_kinds().to_vec();
    kinds.extend([BoardItemId::Segment(id(TRACK)), BoardItemId::Via(id(VIA))]);
    for kind in kinds {
        let copy = BoardClipboard::copy(&source, &[kind], 1.0)
            .unwrap()
            .unwrap();
        let at = Point::new(copy.origin().x + 5.0, copy.origin().y + 5.0);
        let refused = copy
            .paste_command(&two_layers, at, &mut ids_from(100), &mut keep)
            .err();
        assert_eq!(
            refused,
            Some(BoardCommandError::LayerNotOnBoard(INNER.to_owned())),
            "{kind:?}"
        );

        let (command, added) = copy
            .paste_command(&source, at, &mut ids_from(100), &mut keep)
            .expect("the board has the layer");
        let mut engine = BoardEngine::new(source.clone(), 1);
        engine.execute(command).expect("the paste applies");
        let pasted = cloned(engine.board(), added[0]).expect("pasted");
        assert!(item_layers(&pasted).contains(&INNER), "{kind:?}");
    }
}

/// One item on a missing layer refuses the whole paste, as the command
/// refuses any item it cannot add: nothing of the copy is added.
#[test]
fn one_item_on_a_missing_layer_refuses_the_whole_paste() {
    let mut source = four_layer_board();
    source.texts[0].layer = "TopSilkscreen".into();
    let items = [BoardItemId::Text(id(TEXT)), BoardItemId::Zone(id(POUR))];
    let copy = BoardClipboard::copy(&source, &items, 1.0).unwrap().unwrap();
    let refused = copy
        .paste_command(&board(), copy.origin(), &mut ids_from(100), &mut keep)
        .err();
    assert_eq!(
        refused,
        Some(BoardCommandError::LayerNotOnBoard(INNER.to_owned()))
    );
}

#[test]
fn the_preview_draws_the_other_kinds_about_the_origin() {
    let source = board();
    let copy = BoardClipboard::copy(&source, &new_kinds(), 1.0)
        .unwrap()
        .unwrap();
    let preview = copy.preview_board(&source);
    assert_eq!(preview.zones.len(), 1);
    assert_eq!(preview.texts.len(), 1);
    assert_eq!(preview.graphics.len(), 1);
    assert_eq!((preview.free.pads.len(), preview.free.arcs.len()), (1, 1));
    assert_eq!(preview.free.dimensions.len(), 1);
    let o = copy.origin();
    assert_eq!(
        preview.texts[0].position,
        Point::new(32.0 - o.x, 20.0 - o.y)
    );
}
