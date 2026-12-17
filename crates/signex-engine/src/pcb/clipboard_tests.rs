use signex_types::pcb::{PcbBoard, Point, SymbolLink};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::*;
use crate::pcb::BoardEngine;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// U1 at (10, 10) on net GND by its pad, a GND track from (10, 10) to
/// (20, 10) and a VCC via at (20, 14), on a 1 mm grid.
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": id(1),
        "setup": {"grid_size": 1.0},
        "nets": [{"number": 1, "name": "GND"}, {"number": 2, "name": "VCC"}],
        "footprints": [{
            "uuid": id(10), "reference": "U1", "position": {"x": 10.0, "y": 10.0},
            "layer": "TopCopper",
            "pads": [{
                "uuid": id(11), "number": "1", "pad_type": "smd", "shape": "rect",
                "position": {"x": 1.0, "y": 0.0}, "size": {"x": 1.0, "y": 0.5},
                "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "GND"}
            }]
        }],
        "segments": [{
            "uuid": id(20), "start": {"x": 10.0, "y": 10.0}, "end": {"x": 20.0, "y": 10.0},
            "width": 0.25, "layer": "TopCopper", "net": 1
        }],
        "vias": [{"uuid": id(30), "position": {"x": 20.0, "y": 14.0}, "diameter": 0.6, "net": 2}]
    }))
    .unwrap()
}

fn all() -> Vec<BoardItemId> {
    vec![
        BoardItemId::Footprint(id(10)),
        BoardItemId::Segment(id(20)),
        BoardItemId::Via(id(30)),
    ]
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

#[test]
fn a_copy_is_held_about_its_grid_snapped_centre() {
    let copy = BoardClipboard::copy(&board(), &all(), 1.0)
        .unwrap()
        .unwrap();
    // Anchors span (10, 10)..(20, 14): the centre (15, 12) is on the grid.
    assert_eq!(copy.origin(), Point::new(15.0, 12.0));
    assert_eq!(copy.len(), 3);
    let preview = copy.preview_board(&board());
    assert_eq!(preview.footprints[0].position, Point::new(-5.0, -2.0));
    assert_eq!(preview.vias[0].position, Point::new(5.0, 2.0));
}

/// A GND pour on the top copper that follows a Net Blanket (#2664).
fn blanket_pour(uuid: Uuid) -> signex_types::pcb::Zone {
    let mut pour: signex_types::pcb::Zone = serde_json::from_value(serde_json::json!({
        "uuid": uuid, "net": 1, "net_name": "GND", "layer": "TopCopper",
        "fill_type": "pour"
    }))
    .unwrap();
    pour.blanket = Some(signex_types::zone_blanket::BlanketPourLink::new(
        InstancePath::default(),
        id(41),
    ));
    pour
}

#[test]
fn nothing_carried_is_none_and_a_missing_item_is_refused() {
    // A Net Blanket's pour is the one item never carried (#2664, #3508).
    let mut source = board();
    source.zones.push(blanket_pour(id(40)));
    assert_eq!(
        BoardClipboard::copy(&source, &[BoardItemId::Zone(id(40))], 1.0),
        Ok(None)
    );
    // Every kind is carried now, so a missing one of any kind refuses.
    for missing in [BoardItemId::Via(id(99)), BoardItemId::Zone(id(99))] {
        assert_eq!(
            BoardClipboard::copy(&board(), &[missing], 1.0),
            Err(BoardCommandError::ItemNotFound(missing))
        );
    }
}

/// #2664: Copy carries no pour, so Paste and Duplicate never make a second
/// pour following one Net Blanket: with a blanket pour selected beside a
/// track, only the track is carried.
#[test]
fn a_blanket_pour_is_not_carried_so_a_paste_cannot_copy_its_link() {
    let mut source = board();
    let mut pour: signex_types::pcb::Zone = serde_json::from_value(serde_json::json!({
        "uuid": id(40), "net": 1, "net_name": "GND", "layer": "TopCopper",
        "fill_type": "pour"
    }))
    .unwrap();
    pour.blanket = Some(signex_types::zone_blanket::BlanketPourLink::new(
        InstancePath::default(),
        id(41),
    ));
    source.zones.push(pour);
    let items = [BoardItemId::Zone(id(40)), BoardItemId::Segment(id(20))];
    let copy = BoardClipboard::copy(&source, &items, 1.0)
        .unwrap()
        .expect("the track is carried");
    assert_eq!(copy.len(), 1, "the pour is left out");
    let (command, pasted) = copy
        .paste_command(&source, Point::new(0.0, 5.0), &mut ids_from(100), &mut keep)
        .expect("the paste is built");
    assert_eq!(pasted.len(), 1);
    assert!(matches!(pasted[0], BoardItemId::Segment(_)));
    let mut engine = BoardEngine::new(source, 1);
    engine.execute(command).expect("applies");
    let links = engine
        .board()
        .zones
        .iter()
        .filter(|z| z.is_blanket_pour())
        .count();
    assert_eq!(links, 1, "one pour follows the blanket");
}

/// [`board`] with a GND pour (id 40) that follows a Net Blanket by a link
/// written in a form this build cannot read, as a later build may write
/// it: read back through the board file, the link is kept unread.
fn board_with_an_unread_blanket_link() -> PcbBoard {
    use signex_types::format::SnxPcb;
    let mut source = board();
    let mut pour: signex_types::pcb::Zone = serde_json::from_value(serde_json::json!({
        "uuid": id(40), "net": 1, "net_name": "GND", "layer": "TopCopper",
        "outline": [{"x": 0.0, "y": 0.0}, {"x": 5.0, "y": 0.0}, {"x": 5.0, "y": 5.0}],
        "fill_type": "pour"
    }))
    .unwrap();
    let link = signex_types::zone_blanket::BlanketPourLink::new(InstancePath::default(), id(41));
    pour.blanket = Some(link.clone());
    source.zones.push(pour);
    let text = SnxPcb::new(source)
        .write_string()
        .expect("the board writes");
    let text = text.replace(&link.to_string(), "a-link-a-later-build-reads");
    let board = SnxPcb::parse(&text).expect("the board opens").board;
    assert!(!board.zones[0].is_blanket_pour(), "the link is not read");
    board
}

/// #3549 item 5: a pour whose blanket link only a later build reads is not
/// carried either, so a paste cannot make a second pour that build sees
/// following one blanket; a Cut leaves it, as it deletes what it copies.
#[test]
fn a_pour_with_an_unread_blanket_link_is_not_carried() {
    let source = board_with_an_unread_blanket_link();
    let items = [BoardItemId::Zone(id(40)), BoardItemId::Segment(id(20))];
    let copy = BoardClipboard::copy(&source, &items, 1.0)
        .unwrap()
        .expect("the track is carried");
    assert_eq!(copy.len(), 1, "the pour is left out");
    assert_eq!(
        BoardClipboard::carried(&source, &items),
        [BoardItemId::Segment(id(20))]
    );
}

/// A plain pour is carried and cut as any other item.
#[test]
fn a_plain_pour_is_carried() {
    let mut source = board_with_an_unread_blanket_link();
    source.zones[0].unknown.remove("blanket");
    let items = [BoardItemId::Zone(id(40)), BoardItemId::Segment(id(20))];
    assert_eq!(BoardClipboard::carried(&source, &items), items);
    let copy = BoardClipboard::copy(&source, &items, 1.0).unwrap().unwrap();
    assert_eq!(copy.len(), 2);
}

#[test]
fn a_paste_lands_at_the_point_with_new_ids_and_is_one_undo_step() {
    let source = board();
    let copy = BoardClipboard::copy(&source, &all(), 1.0).unwrap().unwrap();
    let (command, added) = copy
        .paste_command(
            &source,
            Point::new(50.0, 50.0),
            &mut ids_from(100),
            &mut keep,
        )
        .expect("the paste is built");
    assert_eq!(added.len(), 3);
    let mut engine = BoardEngine::new(source, 1);
    engine.execute(command).expect("the paste applies");
    let pasted = engine.board();
    assert_eq!(pasted.footprints.len(), 2);
    let fp = &pasted.footprints[1];
    assert_eq!(fp.position, Point::new(45.0, 48.0));
    assert_ne!(fp.uuid, id(10));
    assert_ne!(fp.pads[0].uuid, id(11));
    assert_eq!(pasted.segments[1].start, Point::new(45.0, 48.0));
    assert_eq!(pasted.vias[1].position, Point::new(55.0, 52.0));
    engine.undo().expect("undo").expect("a step");
    assert_eq!(engine.board().footprints.len(), 1);
    assert_eq!(engine.board().segments.len(), 1);
    assert_eq!(engine.board().vias.len(), 1);
}

#[test]
fn copper_keeps_its_net_only_where_the_target_has_that_net() {
    let copy = BoardClipboard::copy(&board(), &all(), 1.0)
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
    let BoardItem::Footprint(fp) = &items[0] else {
        panic!("the footprint comes first")
    };
    let pad_net = fp.pads[0].net.as_ref().expect("GND is kept");
    assert_eq!((pad_net.number, pad_net.name.as_str()), (7, "GND"));
    assert!(matches!(&items[1], BoardItem::Segment(s) if s.net == 7));
    assert!(
        matches!(&items[2], BoardItem::Via(v) if v.net == 0),
        "VCC is gone"
    );

    target.nets.clear();
    let (BoardCommand::AddItems { items }, _) = copy
        .paste_command(&target, Point::new(0.0, 0.0), &mut ids_from(100), &mut keep)
        .expect("the paste is built")
    else {
        panic!("a paste adds items");
    };
    let BoardItem::Footprint(fp) = &items[0] else {
        panic!("the footprint comes first")
    };
    assert_eq!(fp.pads[0].net, None);
}

#[test]
fn a_footprint_takes_the_designator_it_is_given() {
    let copy = BoardClipboard::copy(&board(), &all(), 1.0)
        .unwrap()
        .unwrap();
    let (BoardCommand::AddItems { items }, _) = copy
        .paste_command(
            &board(),
            Point::new(0.0, 0.0),
            &mut ids_from(100),
            &mut |old: &str| (old == "U1").then(|| "U2".to_owned()),
        )
        .expect("the paste is built")
    else {
        panic!("a paste adds items");
    };
    assert!(matches!(&items[0], BoardItem::Footprint(fp) if fp.reference == "U2"));
}

#[test]
fn a_schematic_link_is_kept_only_while_no_footprint_holds_it() {
    let link = SymbolLink::new(InstancePath::root(), [id(500)]);
    let mut source = board();
    source.footprints[0].schematic_link = Some(link.clone());
    let items = [BoardItemId::Footprint(id(10))];
    let copy = BoardClipboard::copy(&source, &items, 1.0).unwrap().unwrap();
    let linked = |target: &PcbBoard| {
        let (BoardCommand::AddItems { items }, _) = copy
            .paste_command(target, Point::new(0.0, 0.0), &mut ids_from(100), &mut keep)
            .expect("the paste is built")
        else {
            panic!("a paste adds items");
        };
        matches!(&items[0], BoardItem::Footprint(fp) if fp.schematic_link.is_some())
    };
    assert!(!linked(&source), "a copy does not claim the placed part");
    let mut cut = source.clone();
    cut.footprints.clear();
    assert!(linked(&cut), "a cut part pasted back stays linked");
}
