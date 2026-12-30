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

/// #3509 (Caner, 2026-12-03): a board-only part goes on the root sheet by
/// the page's right edge, inside the frame, with the board's designator,
/// value and footprint and its pins on no net. Its footprint has no link,
/// so it takes the uuid made from the footprint's and is relinked on Apply.
#[test]
fn a_board_only_part_is_added_on_the_root_sheet_by_its_right_edge() {
    let sheet = sheet();
    let list = takes(&the_board(Some("SDA")), &sheet, &parts());
    let add = list
        .row(&TakeKey::AddPart(u(0xa9)))
        .expect("TP3 has a take");
    assert_eq!(add.blocked, None);
    let unit = board_part_unit(u(0xa9));
    assert!(
        matches!(&add.change, TakeChange::AddPart { reference, pads, sheet, unit: at, relink, binding, footprint_id, .. }
            if reference == "TP3" && pads == &["1".to_string(), "2".to_string()]
                && sheet == &root() && *at == unit && *relink && binding == &bound()
                && footprint_id == "R0603"),
        "{add:?}"
    );
    assert_eq!(unit, board_part_unit(u(0xa9)), "the same uuid every read");
    let edited = run(&sheet, std::slice::from_ref(add));
    let tp3 = edited
        .symbols
        .iter()
        .find(|s| s.reference == "TP3")
        .expect("TP3 placed");
    assert_eq!(tp3.uuid, unit);
    assert_eq!(tp3.value, "TP");
    assert_eq!(tp3.footprint, bound(), "bound to the board's footprint");
    let (width, height) = sheet.paper_mm();
    let part = place::room(tp3.position, 2);
    assert!(
        part.max_x <= width - place::FRAME_INSET && part.min_x >= width / 2.0,
        "by the right edge, inside the frame: {part:?}"
    );
    assert!(
        part.min_y >= place::FRAME_INSET && part.max_y <= height,
        "{part:?}"
    );
    for v in [tp3.position.x, tp3.position.y] {
        assert!(
            ((v / 2.54).round() * 2.54 - v).abs() < 1e-9,
            "{v} on the grid"
        );
    }
    assert_eq!(edited.resolve_lib_symbol(tp3).unwrap().pins.len(), 2);
    assert_eq!(edited.symbols.len(), sheet.symbols.len() + 1);
    assert_eq!(edited.wires.len(), sheet.wires.len(), "its pins on no net");
    assert_eq!(edited.labels.len(), sheet.labels.len());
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
        matches!(&add.change, TakeChange::AddPart { sheet, unit, relink, .. }
            if sheet == &root() && *unit == u(0x999) && !*relink),
        "{add:?}"
    );
    let edited = run(&sheet, std::slice::from_ref(add));
    let tp3 = edited
        .symbols
        .iter()
        .find(|s| s.reference == "TP3")
        .unwrap();
    assert_eq!(tp3.uuid, u(0x999));
    // #3509: bound to the board's footprint, so the part reads as the
    // board has it.
    assert_eq!(tp3.footprint, bound());
}

/// What a part added for an R0603 board footprint binds: the key of the
/// library footprint the board footprint was built from (the fixture's
/// board footprints carry their library source).
fn bound() -> String {
    r0603().source.binding_key()
}

/// #3509 review: the binding is the identity Update PCB compares equal to
/// the board footprint, so the part never asks for a footprint swap. With
/// a library source it is that footprint's key; without one, the name.
#[test]
fn an_added_part_binds_what_update_pcb_reads_as_the_board_footprint() {
    let board = the_board(None);
    let fp = &board.footprints[1];
    let list = takes(&board, &sheet(), &parts());
    let binding = |list: &TakeList| match &list.row(&TakeKey::AddPart(u(0xa9))).unwrap().change {
        TakeChange::AddPart { binding, .. } => binding.clone(),
        other => panic!("{other:?}"),
    };
    let key = binding(&list);
    let named = signex_types::part::FootprintSourceRef::parse(&format!("{key}@1.0.0"))
        .expect("a library footprint key");
    assert_eq!(Some(&named), fp.library_ref.as_ref());
    // Resolved from that key, as the design read does, it is the same
    // footprint: no Footprint change.
    assert_eq!(crate::pcb::eco::diff::change_reason(fp, &r0603()), None);

    let mut plain = the_board(None);
    plain.footprints[1].library_ref = None;
    assert_eq!(binding(&takes(&plain, &sheet(), &parts())), "R0603");
}

/// #3509 review: the uuid made from TP3's footprint is already R9's on the
/// root sheet. TP3's part goes under the next uuid made from its footprint,
/// the very one its board link is set to, and R9 and its link stay as they
/// are.
#[test]
fn a_made_uuid_the_root_sheet_holds_moves_the_part_and_its_link_to_a_free_one() {
    let taken = board_part_unit(u(0xa9));
    let mut sheet = sheet();
    let lib = board_part_symbol("R9", "1k", "R0603", &["1".into(), "2".into()]);
    let body_ref = sheet.embed_body(lib.clone()).unwrap();
    sheet.symbols.push(Symbol {
        uuid: taken,
        lib_id: lib.id,
        body_ref,
        reference: "R9".into(),
        value: "1k".into(),
        position: Point::new(101.6, 50.8),
        ..Default::default()
    });
    let mut parts = parts();
    parts.push(BackPart {
        eco: part("R9", &[taken.as_u128()], "1k", Ok(r0603())),
        shared_sheet: false,
    });
    let mut board = the_board(None);
    let r9 = board_fp(0xa2, "R9", "1k", &[taken.as_u128()], &r0603(), (30.0, 10.0));
    board.footprints.push(r9);

    let list = takes(&board, &sheet, &parts);
    assert!(
        list.row(&TakeKey::AddPart(u(0xa2))).is_none(),
        "R9's link holds"
    );
    let add = list.row(&TakeKey::AddPart(u(0xa9))).expect("TP3").clone();
    assert_eq!(add.blocked, None);
    let TakeChange::AddPart { unit, relink, .. } = add.change.clone() else {
        panic!("{add:?}");
    };
    assert!(relink);
    assert_ne!(unit, taken, "not R9's uuid");
    assert!(sheet.symbols.iter().all(|s| s.uuid != unit), "a free uuid");
    assert_eq!(
        takes(&board, &sheet, &parts).row(&add.key),
        Some(&add),
        "the same uuid every read"
    );

    // The board side: TP3 is linked to exactly that uuid; R9 gains no row.
    let remove_tp3 = crate::pcb::eco::EcoRow::new(
        crate::pcb::eco::EcoKey::RemoveFootprint(u(0xa9)),
        crate::pcb::eco::EcoGroup::RemoveFootprints,
        crate::pcb::eco::EcoChange::RemoveFootprint {
            footprint: u(0xa9),
            reference: "TP3".into(),
        },
        true,
    );
    let eco = crate::pcb::eco::EcoChangeList {
        revision: 1,
        rows: vec![remove_tp3],
        notes: Vec::new(),
        pad_locks: Vec::new(),
    };
    let mut report = crate::pcb::eco::compare(&eco, &crate::pcb::eco::BackChangeList::default());
    report.attach_takes(list.clone());
    let row = report
        .rows
        .iter()
        .find(|r| r.pcb == Some(crate::pcb::eco::EcoKey::RemoveFootprint(u(0xa9))))
        .expect("TP3's row")
        .id();
    report.set_direction(&row, crate::pcb::eco::Direction::UpdateSchematic);
    let (board_side, _) = report.ticks();
    let link = board_side
        .row(&crate::pcb::eco::EcoKey::Link(u(0xa9)))
        .expect("TP3 is linked");
    assert!(
        matches!(&link.change, crate::pcb::eco::EcoChange::Link { link, .. }
            if link.names_part(&root(), &[unit])),
        "{link:?}"
    );
    assert!(
        board_side
            .row(&crate::pcb::eco::EcoKey::Link(u(0xa2)))
            .is_none(),
        "R9's link is untouched"
    );

    // The sheet side places TP3 under the uuid the link names.
    let edited = run(&sheet, std::slice::from_ref(&add));
    let tp3 = edited
        .symbols
        .iter()
        .find(|s| s.reference == "TP3")
        .expect("TP3 placed");
    assert_eq!(tp3.uuid, unit);
    let r9 = edited.symbols.iter().find(|s| s.uuid == taken).unwrap();
    assert_eq!(r9.reference, "R9", "R9 keeps its uuid");
}

/// A sheet that gained the row's uuid since the read refuses the add as a
/// whole: the part never lands under another uuid than its link names.
#[test]
fn a_part_whose_uuid_the_sheet_gained_since_the_read_is_refused() {
    let sheet = sheet();
    let list = takes(&the_board(None), &sheet, &parts());
    let add = list.row(&TakeKey::AddPart(u(0xa9))).expect("TP3");
    let mut gained = sheet.clone();
    gained.wires.push(Wire {
        uuid: board_part_unit(u(0xa9)),
        start: Point::new(10.16, 10.16),
        end: Point::new(20.32, 10.16),
        ..Default::default()
    });
    let mut engine = Engine::new(gained.clone()).unwrap();
    let commands = take_commands(&gained, std::slice::from_ref(add), &mut UuidV7Ids);
    assert!(engine.execute_batch(commands).is_err());
    assert_eq!(engine.document().symbols.len(), gained.symbols.len());
}

/// #3509 (Caner, 2026-12-03): a footprint linked to a unit of a sub-sheet
/// still gets its part on the root sheet, under a new uuid, relinked.
#[test]
fn a_board_part_linked_below_the_root_goes_on_the_root_sheet() {
    let sheet = sheet();
    let mut board = the_board(Some("SDA"));
    let below = signex_types::schematic::InstancePath::root().child(u(0x77));
    board.footprints[1].schematic_link =
        Some(signex_types::pcb::SymbolLink::new(below, [u(0x999)]));
    let list = takes(&board, &sheet, &parts());
    let add = list.row(&TakeKey::AddPart(u(0xa9))).expect("TP3");
    assert!(
        matches!(&add.change, TakeChange::AddPart { sheet, unit, relink, .. }
            if sheet == &root() && *unit == board_part_unit(u(0xa9)) && *relink),
        "{add:?}"
    );
}

/// #3509: parts added together stack down the right edge without
/// overlapping each other or anything already on the sheet, the column
/// already full at the top included.
#[test]
fn added_parts_stack_down_the_right_edge_clear_of_everything() {
    let mut sheet = sheet();
    let (width, _) = sheet.paper_mm();
    // A wire and a label where the first part would otherwise go.
    sheet.wires.push(Wire {
        uuid: u(0x60),
        start: Point::new(width - 30.48, 20.32),
        end: Point::new(width - 15.24, 20.32),
        ..Default::default()
    });
    sheet.labels.push(Label {
        uuid: u(0x61),
        ..Label::new("EDGE", Point::new(width - 25.4, 35.56), LabelType::Net)
    });
    let rows: Vec<TakeRow> = (0..4u128)
        .map(|i| {
            let mut fp = board_fp(
                0xb0 + i,
                &format!("TP{}", 10 + i),
                "TP",
                &[],
                &r0603(),
                (0.0, 0.0),
            );
            fp.schematic_link = None;
            let mut list = takes(&board(vec![fp]), &sheet, &parts());
            list.rows.retain(|r| matches!(r.key, TakeKey::AddPart(_)));
            list.rows.remove(0)
        })
        .collect();
    let before = sheet.clone();
    let edited = run(&sheet, &rows);
    let added: Vec<&Symbol> = edited
        .symbols
        .iter()
        .filter(|s| s.reference.starts_with("TP"))
        .collect();
    assert_eq!(added.len(), 4);
    let boxes: Vec<signex_types::schematic::Aabb> =
        added.iter().map(|s| place::room(s.position, 2)).collect();
    for (i, a) in boxes.iter().enumerate() {
        assert!(
            a.min_x >= width / 2.0 && a.max_x <= width - place::FRAME_INSET,
            "{a:?}"
        );
        for b in &boxes[i + 1..] {
            assert!(!a.overlaps_interior(b), "{a:?} overlaps {b:?}");
        }
        let wire = &before.wires[1];
        let wire_box =
            signex_types::schematic::Aabb::new(wire.start.x, wire.start.y, wire.end.x, wire.end.y);
        assert!(!a.overlaps_interior(&wire_box), "{a:?} on the wire");
        let label = before.labels.last().unwrap().position;
        assert!(!a.contains(label.x, label.y), "{a:?} on the label");
        let r1 = place::room(Point::new(50.8, 50.8), 2);
        assert!(!a.overlaps_interior(&r1), "{a:?} on R1");
    }
}

/// #3909: many parts placed on one sheet resume where the last search for
/// the same pad count stopped instead of testing every taken spot again
/// from the top; the spots are the same as a search from the top each time.
#[test]
fn the_edge_placer_tests_each_taken_spot_once() {
    const PARTS: usize = 150;
    let sheet = sheet();
    let mut resumed = place::EdgePlacer::new(&sheet);
    let mut from_top = place::EdgePlacer::new(&sheet);
    for _ in 0..PARTS {
        from_top.forget_resume();
        assert_eq!(resumed.place(2), from_top.place(2));
    }
    // About eight spots a part: the one taken last, six rows under its
    // fields, then the free one; a column change adds a few.
    assert!(resumed.probes <= 10 * PARTS, "{} spots", resumed.probes);
    assert!(from_top.probes > 10 * PARTS, "{} spots", from_top.probes);

    let mut resumed = place::EdgePlacer::new(&sheet);
    let mut from_top = place::EdgePlacer::new(&sheet);
    for pads in [2, 6, 2, 1, 6, 2, 9, 2].into_iter().cycle().take(PARTS) {
        from_top.forget_resume();
        assert_eq!(resumed.place(pads), from_top.place(pads), "{pads} pads");
    }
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

/// R1 alone on the board, pad 1 on the board net `VCC`.
fn vcc_board() -> PcbBoard {
    let mut r1 = board_fp(0xa1, "R1", "10k", &[R1], &r0603(), (10.0, 10.0));
    r1.pads[0].net = Some(PadNet {
        number: 2,
        name: "VCC".into(),
    });
    board(vec![r1])
}

/// #3682, the required case: an in-sync design (board net `VCC`, the
/// schematic's `VCC` label on R1's pin) plus one padded `" VCC "` label on
/// the same net. Everything the take reads is derived from the netlist, as
/// Update Schematic derives it; nothing is taken.
#[test]
fn an_in_sync_design_with_one_padded_label_takes_nothing() {
    let mut sheet = sheet();
    sheet.labels[0].text = "VCC".into();
    sheet.labels.push(Label {
        uuid: u(0x52),
        ..Label::new(" VCC ", Point::new(36.83, 50.8), LabelType::Net)
    });
    let netlist = signex_net::build_netlist(&sheet);
    let mut pin_nets = HashMap::new();
    for net in &netlist.nets {
        for t in &net.terminals {
            pin_nets.insert((root(), t.symbol, t.pin.clone()), net.name.clone());
        }
    }
    let net_of_wire = |wire| (netlist.nets.iter()).find(|n| n.wires.contains(&wire));
    let label_nets: HashMap<_, String> = (sheet.labels.iter())
        .filter_map(|l| {
            let net = net_of_wire(signex_net::wire_at_point(&sheet, &l.position)?)?;
            Some((l.uuid, net.name.clone()))
        })
        .collect();
    let net_names: HashSet<String> = netlist.nets.iter().map(|n| n.name.clone()).collect();
    assert!(
        net_names.contains("VCC"),
        "the net shows VCC: {net_names:?}"
    );
    let board = vcc_board();
    let sheets = [TakeSheet {
        placement: root(),
        sheet: &sheet,
        shared: false,
        label_nets,
    }];
    let list = diff_takes(&TakeInput {
        board: &board,
        parts: &parts(),
        sheets: &sheets,
        net_names: &net_names,
        pin_nets: &pin_nets,
    });
    // `diff_takes` lists a removal for each part it is handed, so R1's row
    // is the fixture's; no pad, label or added-part row is taken.
    assert!(
        list.rows.iter().all(TakeRow::removes_part),
        "{:?}",
        list.rows
    );
}

/// #4424: R1's one pin lists both pads (`1,2`) and is on `VCC`; the board
/// has both pads on `VCC`. Each pad finds the pin through its own pad of the
/// list, so nothing is taken.
#[test]
fn a_pin_listing_both_pads_in_sync_with_the_board_takes_nothing() {
    let mut board = vcc_board();
    board.footprints[0].pads[1].net = board.footprints[0].pads[0].net.clone();
    let list = pad_list_takes(&board);
    assert!(
        list.rows.iter().all(TakeRow::removes_part),
        "{:?}",
        list.rows
    );
}

/// #4424: the board puts pad 1 of R1's pin `1,2` on `VCC`, as the schematic
/// has it, and pad 2 on `GND`. Pad 2's row may not move the whole pin to
/// `GND`: it is blocked with the reason.
#[test]
fn a_pin_whose_listed_pads_are_on_different_board_nets_is_blocked() {
    let mut board = vcc_board();
    board.footprints[0].pads[1].net = Some(PadNet {
        number: 3,
        name: "GND".into(),
    });
    let list = pad_list_takes(&board);
    let pad2 = board.footprints[0].pads[1].uuid;
    let row = list.row(&TakeKey::PadNet(pad2)).expect("pad 2 has a take");
    assert_eq!(row.blocked, Some(TakeBlock::PadsOnSeveralNets));
    let pad1 = board.footprints[0].pads[0].uuid;
    assert!(
        list.row(&TakeKey::PadNet(pad1)).is_none(),
        "pad 1 is in sync"
    );
}

/// R1 with one pin listing pads `1,2` on the `VCC` label, taken against
/// `board`.
fn pad_list_takes(board: &PcbBoard) -> TakeList {
    let mut sheet = sheet();
    let lib = board_part_symbol("R1", "10k", "R0603", &["1,2".into()]);
    sheet.lib_symbols.clear();
    sheet.symbols[0].body_ref = sheet.embed_body(lib).unwrap();
    sheet.labels[0].text = "VCC".into();
    let netlist = signex_net::build_netlist(&sheet);
    let mut pin_nets = HashMap::new();
    for net in &netlist.nets {
        for t in &net.terminals {
            pin_nets.insert((root(), t.symbol, t.pin.clone()), net.name.clone());
        }
    }
    assert_eq!(pin_nets.len(), 2, "a terminal per listed pad: {pin_nets:?}");
    let sheets = [TakeSheet {
        placement: root(),
        sheet: &sheet,
        shared: false,
        label_nets: HashMap::from([(u(SDA), "VCC".into())]),
    }];
    let net_names: HashSet<String> = netlist.nets.iter().map(|n| n.name.clone()).collect();
    diff_takes(&TakeInput {
        board,
        parts: &parts(),
        sheets: &sheets,
        net_names: &net_names,
        pin_nets: &pin_nets,
    })
}

/// #3682: a net whose labels are all padded shows `" VCC "`; the board
/// keeps `VCC`. That is the same net, so nothing is taken: no pin move, no
/// new label, no detach.
#[test]
fn a_padded_spelling_of_the_board_net_takes_nothing() {
    let mut sheet = sheet();
    sheet.labels[0].text = " VCC".into();
    sheet.labels[1].text = " VCC ".into();
    let board = vcc_board();
    let sheets = [TakeSheet {
        placement: root(),
        sheet: &sheet,
        shared: false,
        label_nets: HashMap::from([(u(SDA), " VCC ".into()), (u(SCL), " VCC ".into())]),
    }];
    let net_names: HashSet<String> = [" VCC ".into()].into();
    let pin_nets = HashMap::from([((root(), u(R1), "1".to_string()), " VCC ".to_string())]);
    let list = diff_takes(&TakeInput {
        board: &board,
        parts: &parts(),
        sheets: &sheets,
        net_names: &net_names,
        pin_nets: &pin_nets,
    });
    // `diff_takes` lists a removal for each part it is handed, so R1's row
    // is the fixture's; no pad, label or added-part row is taken.
    assert!(
        list.rows.iter().all(TakeRow::removes_part),
        "{:?}",
        list.rows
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
