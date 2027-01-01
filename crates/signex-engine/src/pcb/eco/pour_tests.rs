//! #2664 — Net Blanket board pours in the change list: a blanket that asks
//! for a pour gets one over the board outline, the pour follows the
//! blanket's later edits, and goes when the blanket no longer asks for it.

use signex_types::pcb::{PcbBoard, Zone};
use signex_types::schematic::{
    BlanketBoardPour, BlanketPour, InstancePath, Point, SchDirective, SchematicSheet,
};
use signex_types::zone_blanket::BlanketPourLink;
use signex_types::zone_pour::POUR_FILL;

use super::fixture::*;
use super::net_tests::{execute, parts, placed, synced, wired};
use super::*;
use crate::pcb::BoardEngine;

const BLANKET: u128 = 0xb1a;

fn want(net: &str, layer: &str, priority: u32) -> BlanketPourWant {
    BlanketPourWant {
        link: BlanketPourLink::new(root(), u(BLANKET)),
        net: net.into(),
        layer: layer.into(),
        priority,
    }
}

fn pour_rows(list: &EcoChangeList) -> Vec<&EcoRow> {
    list.rows
        .iter()
        .filter(|r| r.group == EcoGroup::Pours)
        .collect()
}

fn blanket_pours(board: &PcbBoard) -> Vec<&Zone> {
    board.zones.iter().filter(|z| z.is_blanket_pour()).collect()
}

fn number_of(board: &PcbBoard, name: &str) -> u32 {
    board
        .nets
        .iter()
        .find(|n| n.name == name)
        .map(|n| n.number)
        .expect("the net is on the board")
}

/// A synced board with the GND pour of one blanket on the bottom copper.
fn poured() -> Design {
    let mut design = synced();
    design.pours = vec![want("GND", "BottomCopper", 2)];
    let list = design.diff();
    execute(&mut design, &list);
    design
}

#[test]
fn a_blanket_pour_is_added_over_the_board_outline() {
    let mut design = synced();
    design.pours = vec![want("GND", "BottomCopper", 2)];
    let list = design.diff();
    let rows = pour_rows(&list);
    assert_eq!(rows.len(), 1, "{:?}", list.rows);
    assert!(matches!(rows[0].change, EcoChange::AddPour { .. }));
    assert!(rows[0].on && rows[0].blocked.is_none());
    assert!(rows[0].needs.is_empty(), "GND is on the board");

    execute(&mut design, &list);
    let pours = blanket_pours(&design.board);
    assert_eq!(pours.len(), 1);
    let zone = pours[0];
    assert_eq!(zone.net_name, "GND");
    assert_eq!(zone.net, number_of(&design.board, "GND"));
    assert_eq!(zone.layer, "BottomCopper");
    assert_eq!(zone.priority, 2);
    assert_eq!(zone.fill_type, POUR_FILL);
    assert_eq!(zone.outline, design.board.outline);
    assert_eq!(zone.blanket, Some(BlanketPourLink::new(root(), u(BLANKET))));
    assert!(design.diff().rows.is_empty(), "the pour is kept as it is");
}

/// #3682: the board saved the net as " GND "; a blanket asking for GND
/// pours on that net, under the board's spelling, when the list is applied.
#[test]
fn a_blanket_pour_lands_on_the_boards_padded_spelling_of_its_net() {
    let mut design = synced();
    for net in design.board.nets.iter_mut().filter(|n| n.name == "GND") {
        net.name = " GND ".into();
    }
    design.pours = vec![want("GND", "BottomCopper", 2)];
    let list = design.diff();
    let rows = pour_rows(&list);
    assert_eq!(rows.len(), 1, "{:?}", list.rows);
    assert!(
        rows[0].needs.is_empty() && rows[0].blocked.is_none(),
        "{rows:?}"
    );

    execute(&mut design, &list);
    let pours = blanket_pours(&design.board);
    assert_eq!(pours.len(), 1, "the pour was made");
    assert_eq!(pours[0].net, number_of(&design.board, " GND "));
    assert_eq!(pours[0].net_name, " GND ");
}

#[test]
fn the_pour_follows_a_new_net_and_priority_and_keeps_its_shape() {
    let mut design = poured();
    let id = blanket_pours(&design.board)[0].uuid;
    let reshaped = vec![
        Point::new(0.0, 0.0),
        Point::new(20.0, 0.0),
        Point::new(20.0, 20.0),
    ];
    if let Some(zone) = design.board.zones.iter_mut().find(|z| z.uuid == id) {
        zone.outline = reshaped.clone();
    }
    design.pours = vec![want("VCC", "BottomCopper", 5)];
    let list = design.diff();
    let rows = pour_rows(&list);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key, EcoKey::ChangePour(id));

    execute(&mut design, &list);
    let pours = blanket_pours(&design.board);
    assert_eq!(pours.len(), 1);
    assert_eq!(pours[0].uuid, id, "the same pour, changed");
    assert_eq!(pours[0].net_name, "VCC");
    assert_eq!(pours[0].net, number_of(&design.board, "VCC"));
    assert_eq!(pours[0].priority, 5);
    assert_eq!(pours[0].outline, reshaped, "the user's outline is kept");
    assert!(design.diff().rows.is_empty());
}

#[test]
fn a_pour_the_blanket_no_longer_asks_for_is_removed() {
    let mut design = poured();
    let id = blanket_pours(&design.board)[0].uuid;
    design.pours = Vec::new();
    let list = design.diff();
    let rows = pour_rows(&list);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key, EcoKey::RemovePour(id));
    execute(&mut design, &list);
    assert!(blanket_pours(&design.board).is_empty());
    assert!(design.diff().rows.is_empty());
}

/// `poured()` with its blanket pour locked (#2582).
fn locked_pour() -> (Design, uuid::Uuid) {
    let mut design = poured();
    let id = blanket_pours(&design.board)[0].uuid;
    for zone in design.board.zones.iter_mut().filter(|z| z.uuid == id) {
        zone.locked = true;
    }
    (design, id)
}

#[test]
fn a_locked_blanket_pour_survives_update_pcb_with_its_remove_row_blocked() {
    let (mut design, id) = locked_pour();
    design.pours = Vec::new();
    let list = design.diff();
    let rows = pour_rows(&list);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key, EcoKey::RemovePour(id));
    assert_eq!(rows[0].blocked, Some(EcoBlock::PourLocked));
    assert!(!rows[0].on, "a blocked row is never ticked");
    assert!(!list.applies(rows[0]));

    execute(&mut design, &list);
    let pours = blanket_pours(&design.board);
    assert_eq!(pours.len(), 1, "the locked pour is kept");
    assert_eq!(pours[0].uuid, id);
    assert!(pours[0].locked);
}

#[test]
fn a_change_on_a_locked_pour_is_blocked_and_the_other_rows_still_apply() {
    let (mut design, id) = locked_pour();
    design.pours = vec![want("VCC", "BottomCopper", 5)];
    design.parts[0].value = "22k".into();
    let list = design.diff();
    let change = pour_rows(&list)[0];
    assert_eq!(change.key, EcoKey::ChangePour(id));
    assert_eq!(change.blocked, Some(EcoBlock::PourLocked));
    assert!(!list.applies(change));
    let value = list
        .rows
        .iter()
        .find(|r| matches!(&r.change, EcoChange::SetValue { to, .. } if to == "22k"))
        .expect("the value row");
    assert!(list.applies(value), "{:?}", list.rows);
    let engine = BoardEngine::new(design.board.clone(), design.revision);
    assert_eq!(
        check(&list, &engine),
        Ok(()),
        "one locked pour refuses nothing else"
    );

    execute(&mut design, &list);
    let pour = blanket_pours(&design.board)[0];
    assert_eq!(pour.uuid, id);
    assert_eq!(pour.net_name, "GND", "the locked pour keeps its net");
    assert_eq!(pour.priority, 2);
    let r1 = design.board.footprints.iter().find(|f| f.reference == "R1");
    assert_eq!(r1.map(|f| f.value.as_str()), Some("22k"));
}

#[test]
fn moving_the_pour_to_another_layer_adds_there_and_removes_the_old_one() {
    let mut design = poured();
    let old = blanket_pours(&design.board)[0].uuid;
    design.pours = vec![want("GND", "TopCopper", 2)];
    let list = design.diff();
    let keys: Vec<&EcoKey> = pour_rows(&list).iter().map(|r| &r.key).collect();
    assert_eq!(keys.len(), 2, "{keys:?}");
    assert!(keys.contains(&&EcoKey::RemovePour(old)));
    execute(&mut design, &list);
    let pours = blanket_pours(&design.board);
    assert_eq!(pours.len(), 1);
    assert_eq!(pours[0].layer, "TopCopper");
}

#[test]
fn a_pour_from_a_sheet_that_could_not_be_read_is_kept() {
    let mut design = poured();
    design.pours = Vec::new();
    design.unreadable = vec![root()];
    assert!(pour_rows(&design.diff()).is_empty());
}

#[test]
fn a_pour_on_a_new_net_needs_the_row_that_adds_the_net() {
    let mut design = Design::new(placed(), parts(), wired());
    design.pours = vec![want("GND", "TopCopper", 0)];
    let mut list = design.diff();
    let pour = pour_rows(&list)[0].clone();
    assert_eq!(pour.needs, vec![EcoKey::AddNet("GND".into())]);
    assert!(list.applies(&pour));

    list.set_on(&EcoKey::AddNet("GND".into()), false);
    let pour = list.row(&pour.key).cloned().expect("still listed");
    assert!(!list.applies(&pour), "no pour on a net the board lacks");

    let list = design.diff();
    execute(&mut design, &list);
    let pours = blanket_pours(&design.board);
    assert_eq!(pours[0].net, number_of(&design.board, "GND"));
}

#[test]
fn a_pour_on_a_net_the_design_lacks_is_blocked() {
    let mut design = synced();
    design.pours = vec![want("NOPE", "TopCopper", 0)];
    let list = design.diff();
    let rows = pour_rows(&list);
    assert_eq!(
        rows[0].blocked,
        Some(EcoBlock::PourNetMissing("NOPE".into()))
    );
    assert!(!rows[0].on);
}

#[test]
fn a_board_without_an_outline_blocks_the_pour() {
    let mut design = synced();
    design.board.outline.clear();
    design.pours = vec![want("GND", "TopCopper", 0)];
    let list = design.diff();
    assert_eq!(pour_rows(&list)[0].blocked, Some(EcoBlock::NoBoardOutline));
}

#[test]
fn an_unticked_pour_stays_unticked_after_a_refresh() {
    let mut design = synced();
    design.pours = vec![want("GND", "TopCopper", 0)];
    let mut list = design.diff();
    let key = pour_rows(&list)[0].key.clone();
    list.set_on(&key, false);
    let mut again = design.diff();
    again.keep_choices_from(&list, &design.input());
    assert!(!again.row(&key).expect("listed").on);
}

#[test]
fn compare_board_leaves_the_pour_rows_to_update_pcb() {
    let mut design = synced();
    design.pours = vec![want("GND", "TopCopper", 0)];
    let report = compare(&design.diff(), &BackChangeList::default());
    assert!(report.rows.is_empty(), "{:?}", report.rows);
}

fn blanket(id: u128, board_pour: Option<BlanketBoardPour>) -> SchDirective {
    SchDirective::Blanket {
        uuid: u(id),
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 10.0),
        net_class: None,
        erc_exclusions: Vec::new(),
        track_width: None,
        pour: BlanketPour::Normal,
        include_edge_nets: false,
        board_pour,
        display: Default::default(),
        color: None,
        fill: None,
        line_style: None,
    }
}

#[test]
fn the_wants_are_one_per_net_and_copper_layer_first_blanket_first() {
    let pour = |net: &str, layers: &[&str], priority| BlanketBoardPour {
        net: net.into(),
        layers: layers.iter().map(|l| l.to_string()).collect(),
        priority,
    };
    let sheet = SchematicSheet {
        directives: vec![
            blanket(
                1,
                Some(pour(
                    "GND",
                    &["TopCopper", "TopSilkscreen", "BottomCopper"],
                    1,
                )),
            ),
            blanket(2, Some(pour("GND", &["BottomCopper"], 9))),
            blanket(3, Some(pour("  ", &["TopCopper"], 0))),
            blanket(4, None),
        ],
        ..Default::default()
    };
    let child = InstancePath::from_chain(vec![u(0xc0)]);
    let wants = blanket_pour_wants(&[(child.clone(), &sheet)]);
    let first = BlanketPourLink::new(child, u(1));
    assert_eq!(
        wants,
        vec![
            BlanketPourWant {
                link: first.clone(),
                net: "GND".into(),
                layer: "TopCopper".into(),
                priority: 1,
            },
            BlanketPourWant {
                link: first,
                net: "GND".into(),
                layer: "BottomCopper".into(),
                priority: 1,
            },
        ]
    );
}
