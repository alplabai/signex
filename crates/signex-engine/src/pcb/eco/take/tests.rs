//! #2691 — the takes: a board-only part added to the schematic, a part the
//! board lacks removed from it, and a pin moved to the board's net, each
//! listed with what blocks it and turned into sheet commands.

use std::collections::{HashMap, HashSet};

use signex_types::object_id::UuidV7Ids;
use signex_types::pcb::{PadNet, PcbBoard};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, Symbol, Wire};

use super::part_symbol::board_part_symbol;
use super::*;
use crate::Engine;
use crate::pcb::eco::BackPart;
use crate::pcb::eco::fixture::{board, board_fp, part, r0603, root, u};

const R1: u128 = 0x101;
const WIRE: u128 = 0x40;
const SDA: u128 = 0x50;
const SCL: u128 = 0x51;

/// R1 at (50.8, 50.8): pin 1's tip at (43.18, 50.8), wired 12.7 mm left to
/// an SDA label; an SCL label elsewhere on the sheet.
fn sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        paper_size: "A4".into(),
        ..Default::default()
    };
    let lib = board_part_symbol("R1", "10k", "R0603", &["1".into(), "2".into()]);
    let body_ref = sheet.embed_body(lib.clone()).unwrap();
    sheet.symbols.push(Symbol {
        uuid: u(R1),
        lib_id: lib.id,
        body_ref,
        reference: "R1".into(),
        value: "10k".into(),
        position: Point::new(50.8, 50.8),
        ..Default::default()
    });
    sheet.wires.push(Wire {
        uuid: u(WIRE),
        start: Point::new(43.18, 50.8),
        end: Point::new(30.48, 50.8),
        ..Default::default()
    });
    for (id, text, at) in [(SDA, "SDA", (30.48, 50.8)), (SCL, "SCL", (101.6, 101.6))] {
        sheet.labels.push(Label {
            uuid: u(id),
            ..Label::new(text, Point::new(at.0, at.1), LabelType::Net)
        });
    }
    sheet
}

fn parts() -> Vec<BackPart> {
    vec![BackPart {
        eco: part("R1", &[R1], "10k", Ok(r0603())),
        shared_sheet: false,
    }]
}

/// R1 on the board with pad 1 on `net`, and TP3, a footprint with no part.
fn the_board(net: Option<&str>) -> PcbBoard {
    let mut r1 = board_fp(0xa1, "R1", "10k", &[R1], &r0603(), (10.0, 10.0));
    r1.pads[0].net = net.map(|name| PadNet {
        number: 2,
        name: name.into(),
    });
    let tp3 = board_fp(0xa9, "TP3", "TP", &[], &r0603(), (20.0, 10.0));
    board(vec![r1, tp3])
}

fn takes(board: &PcbBoard, sheet: &SchematicSheet, parts: &[BackPart]) -> TakeList {
    let sheets = [TakeSheet {
        placement: root(),
        sheet,
        shared: false,
        label_nets: HashMap::from([(u(SDA), "SDA".into()), (u(SCL), "SCL".into())]),
    }];
    let net_names: HashSet<String> = ["SDA".into(), "SCL".into(), "GND".into()].into();
    let pin_nets = HashMap::from([((root(), u(R1), "1".to_string()), "SDA".to_string())]);
    diff_takes(&TakeInput {
        board,
        parts,
        sheets: &sheets,
        net_names: &net_names,
        pin_nets: &pin_nets,
    })
}

fn run(sheet: &SchematicSheet, rows: &[TakeRow]) -> SchematicSheet {
    let mut engine = Engine::new(sheet.clone()).unwrap();
    engine
        .execute_batch(take_commands(sheet, rows, &mut UuidV7Ids))
        .unwrap();
    engine.document().clone()
}

fn pad_take(list: &TakeList) -> &TakeRow {
    list.row(&TakeKey::PadNet(u(0xa100)))
        .expect("pad 1 has a take")
}

#[test]
fn a_board_only_part_is_added_off_the_root_page() {
    let sheet = sheet();
    let list = takes(&the_board(Some("SDA")), &sheet, &parts());
    let add = list
        .row(&TakeKey::AddPart(u(0xa9)))
        .expect("TP3 has a take");
    assert_eq!(add.blocked, None);
    assert!(
        matches!(&add.change, TakeChange::AddPart { reference, pads, .. }
            if reference == "TP3" && pads == &["1".to_string(), "2".to_string()])
    );
    let edited = run(&sheet, std::slice::from_ref(add));
    let tp3 = edited
        .symbols
        .iter()
        .find(|s| s.reference == "TP3")
        .expect("TP3 placed");
    assert_eq!(tp3.value, "TP");
    assert!(tp3.position.x > sheet.paper_mm().0, "off the page");
    assert_eq!(edited.resolve_lib_symbol(tp3).unwrap().pins.len(), 2);
    assert_eq!(edited.symbols.len(), sheet.symbols.len() + 1);
}

/// A footprint still linked to a part that is gone from its sheet gets the
/// part back under the link's unit uuid, so the link holds again.
#[test]
fn a_board_part_returns_under_its_links_unit() {
    let sheet = sheet();
    let mut board = the_board(Some("SDA"));
    board.footprints[1].schematic_link =
        Some(signex_types::pcb::SymbolLink::new(root(), [u(0x999)]));
    let list = takes(&board, &sheet, &parts());
    let add = list
        .row(&TakeKey::AddPart(u(0xa9)))
        .expect("TP3 has a take");
    assert!(
        matches!(&add.change, TakeChange::AddPart { sheet, unit, .. }
            if sheet == &root() && *unit == Some(u(0x999))),
        "{add:?}"
    );
    let edited = run(&sheet, std::slice::from_ref(add));
    let tp3 = edited
        .symbols
        .iter()
        .find(|s| s.reference == "TP3")
        .unwrap();
    assert_eq!(tp3.uuid, u(0x999));
    assert!(
        tp3.footprint.is_empty(),
        "Assign Footprints binds it (#2653)"
    );
}

#[test]
fn a_board_part_with_a_designator_the_schematic_has_is_blocked() {
    let mut board = the_board(None);
    board.footprints[1].reference = "R1".into();
    let list = takes(&board, &sheet(), &parts());
    assert_eq!(
        list.row(&TakeKey::AddPart(u(0xa9))).unwrap().blocked,
        Some(TakeBlock::DuplicateDesignator("R1".into()))
    );
    board.footprints[1].reference = "TP?".into();
    let list = takes(&board, &sheet(), &parts());
    assert_eq!(
        list.row(&TakeKey::AddPart(u(0xa9))).unwrap().blocked,
        Some(TakeBlock::BoardNotAnnotated)
    );
}

#[test]
fn a_pin_moves_to_the_board_net_with_its_own_wire_run() {
    let sheet = sheet();
    let list = takes(&the_board(Some("SCL")), &sheet, &parts());
    let take = pad_take(&list);
    assert_eq!(take.blocked, None);
    let TakeChange::PadNet(pin) = &take.change else {
        panic!("a pin take: {take:?}");
    };
    assert_eq!(pin.detach.wires, vec![u(WIRE)]);
    assert_eq!(pin.detach.labels, vec![u(SDA)], "it named only the run");
    assert_eq!(pin.label, Some((LabelType::Net, "SCL".into())));
    assert_eq!(pin.tip.um_key(), Point::new(43.18, 50.8).um_key());

    let edited = run(&sheet, std::slice::from_ref(take));
    assert!(
        edited.wires.iter().all(|w| w.uuid != u(WIRE)),
        "run taken off"
    );
    assert!(
        edited
            .labels
            .iter()
            .any(|l| l.text == "SCL" && l.position.um_key() == pin.tip.um_key()),
        "a label of the board's net on the tip"
    );
    assert!(
        edited.labels.iter().all(|l| l.uuid != u(SDA)),
        "the label on the run's loose end goes with it"
    );
    assert!(
        edited.labels.iter().any(|l| l.uuid == u(SCL)),
        "others stay"
    );
}

#[test]
fn a_pin_the_board_has_on_no_net_is_disconnected() {
    let sheet = sheet();
    let list = takes(&the_board(None), &sheet, &parts());
    let take = pad_take(&list);
    assert_eq!(take.blocked, None);
    let edited = run(&sheet, std::slice::from_ref(take));
    assert!(edited.wires.is_empty());
    let texts: Vec<&str> = edited.labels.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(
        texts,
        vec!["SCL"],
        "the run's SDA label off, no label added"
    );
}

#[test]
fn a_pin_net_needs_a_label_on_its_sheet_or_a_new_net() {
    let list = takes(&the_board(Some("GND")), &sheet(), &parts());
    assert_eq!(
        pad_take(&list).blocked,
        Some(TakeBlock::NetNotOnSheet("GND".into()))
    );
    // A net the schematic does not have gets a new label.
    let list = takes(&the_board(Some("NEW")), &sheet(), &parts());
    let TakeChange::PadNet(pin) = &pad_take(&list).change else {
        panic!("a pin take");
    };
    assert_eq!(pin.label, Some((LabelType::Net, "NEW".into())));
}

#[test]
fn a_wired_shared_or_locked_pin_is_blocked() {
    let mut wired = sheet();
    wired.wires.push(Wire {
        uuid: u(0x41),
        start: Point::new(43.18, 50.8),
        end: Point::new(43.18, 60.96),
        ..Default::default()
    });
    let list = takes(&the_board(Some("SCL")), &wired, &parts());
    assert_eq!(pad_take(&list).blocked, Some(TakeBlock::PinWired));

    let mut locked = sheet();
    locked.wires[0].locked = true;
    let list = takes(&the_board(Some("SCL")), &locked, &parts());
    assert_eq!(pad_take(&list).blocked, Some(TakeBlock::Locked));

    let mut shared = parts();
    shared[0].shared_sheet = true;
    let list = takes(&the_board(Some("SCL")), &sheet(), &shared);
    assert_eq!(
        list.row(&TakeKey::RemovePart {
            sheet: root(),
            part: u(R1)
        })
        .unwrap()
        .blocked,
        Some(TakeBlock::SharedSheet)
    );
}

#[test]
fn a_part_the_board_lacks_is_removed_from_its_sheet() {
    let sheet = sheet();
    let list = takes(&the_board(Some("SDA")), &sheet, &parts());
    let remove = list
        .row(&TakeKey::RemovePart {
            sheet: root(),
            part: u(R1),
        })
        .expect("R1 has a take");
    assert_eq!(remove.blocked, None);
    assert!(remove.removes_part());
    let edited = run(&sheet, std::slice::from_ref(remove));
    assert!(edited.symbols.iter().all(|s| s.uuid != u(R1)));

    let mut locked = sheet.clone();
    locked.symbols[0].locked = true;
    let list = takes(&the_board(Some("SDA")), &locked, &parts());
    assert_eq!(
        list.row(&TakeKey::RemovePart {
            sheet: root(),
            part: u(R1)
        })
        .unwrap()
        .blocked,
        Some(TakeBlock::Locked)
    );
}

#[test]
fn a_blocked_take_writes_nothing() {
    let sheet = sheet();
    let mut list = takes(&the_board(Some("SCL")), &sheet, &parts());
    list.block_shared(|_| true);
    assert!(list.rows.iter().all(|r| r.blocked.is_some()));
    assert!(take_commands(&sheet, &list.rows, &mut UuidV7Ids).is_empty());
}

#[test]
fn two_pins_sharing_one_run_delete_it_once() {
    let sheet = sheet();
    let list = takes(&the_board(Some("SCL")), &sheet, &parts());
    let take = pad_take(&list).clone();
    let commands = take_commands(&sheet, &[take.clone(), take], &mut UuidV7Ids);
    // The pin's run is its wire and the SDA label on the run's loose end
    // (`a_pin_moves_to_the_board_net_with_its_own_wire_run` pins that
    // detach): one delete
    // selection names each of the two once, not twice.
    let deletes: Vec<Vec<Uuid>> = commands
        .iter()
        .filter_map(|c| match c {
            crate::Command::DeleteSelection { items } => {
                Some(items.iter().map(|i| i.uuid).collect())
            }
            _ => None,
        })
        .collect();
    assert_eq!(deletes, vec![vec![u(WIRE), u(SDA)]]);
}
