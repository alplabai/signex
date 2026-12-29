//! #1312 review of #2271: net sync never guesses a pin map, never reuses a
//! number it frees, and never drops a net a kept pad still names.

use signex_types::part::{FootprintResolveError, PinPadMap};
use signex_types::pcb::Point;
use signex_types::pcb_sketch::{BoardSketch, PcbHole};

use super::fixture::*;
use super::net_tests::{
    assert_consistent, execute, net_of, number_of, pad_key, parts, placed, synced, wired,
};
use super::*;

/// The wired design with R1's pins swapped: pin 2 on VCC, pin 1 on SIG.
fn swapped_r1() -> signex_types::net::Netlist {
    netlist(&[
        ("VCC", &[(0x101, "R1", "2")]),
        ("SIG", &[(0x101, "R1", "1"), (0x102, "R2", "1")]),
        ("GND", &[(0x102, "R2", "2")]),
    ])
}

fn pad_rows_of(list: &EcoChangeList, footprint: u128) -> usize {
    list.rows
        .iter()
        .filter(|r| matches!(r.key, EcoKey::PadNet { footprint: f, .. } if f == u(footprint)))
        .count()
}

/// Blocker 1: R1 maps pin 1 to pad 2. Once its library is gone the part's
/// pin map is unknown: nothing renames or re-nets its pads, and a note says
/// why.
#[test]
fn an_unresolvable_footprint_keeps_its_pads_out_of_net_sync() {
    let mut design = Design::new(placed(), parts(), wired());
    let mut mapped = r0603();
    mapped.pin_map = PinPadMap::from_pairs([("1", "2"), ("2", "1")]);
    design.parts[0].footprint = Ok(mapped);
    let list = design.diff();
    execute(&mut design, &list);
    assert!(design.diff().rows.is_empty());
    assert_eq!(net_of(&design.board, "R1", "1"), Some("SIG"));

    design.parts[0].footprint = Err(FootprintResolveError::NotFound {
        library: u(LIB),
        footprint: u(0x603),
        version: "1.0.0".into(),
    });
    let list = design.diff();
    assert!(list.rows.is_empty(), "{}", report_text(&list));
    assert!(
        list.notes.iter().any(|n| matches!(
            n,
            EcoNote::FootprintUnresolved { footprint, reference, .. }
                if *footprint == u(0xa1) && reference == "R1"
        )),
        "{}",
        report_text(&list)
    );
    assert!(
        !list
            .notes
            .iter()
            .any(|n| matches!(n, EcoNote::Net(text) if text.contains("R1."))),
        "the note covers the part's pins: {}",
        report_text(&list)
    );
}

/// A part that binds no footprint, matched to a board footprint with no
/// library link, has no pin map to lose: its pads still sync pin n on pad n.
#[test]
fn a_part_binding_no_footprint_still_syncs_one_to_one() {
    let mut design = synced();
    for f in &mut design.board.footprints {
        f.library_ref = None;
    }
    design.parts[0].footprint = Err(FootprintResolveError::NoFootprint);
    design.netlist = swapped_r1();
    let list = design.diff();
    assert_eq!(pad_rows_of(&list, 0xa1), 2, "{}", report_text(&list));
    assert!(
        !list
            .notes
            .iter()
            .any(|n| matches!(n, EcoNote::FootprintUnresolved { .. }))
    );
}

/// The same holds for a part that could not be read back.
#[test]
fn an_unread_parts_pads_are_left_out_of_net_sync() {
    let mut design = synced();
    design.parts[0].read = false;
    design.parts[0].footprint = Err(FootprintResolveError::NoFootprint);
    design.netlist = swapped_r1();
    let list = design.diff();
    assert_eq!(pad_rows_of(&list, 0xa1), 0, "{}", report_text(&list));
}

/// Finding 2: GND loses its last pad and a new net NEW arrives with GND's
/// id. NEW takes a fresh number, so GND is removed and NEW added, never a
/// rename; unticking the pad row that empties GND keeps the board
/// consistent.
#[test]
fn a_number_freed_in_a_sync_is_not_reused_as_a_rename() {
    let mut design = synced();
    let gnd = number_of(&design.board, "GND");
    design.parts.push(part("C1", &[0x301], "100n", Ok(r0603())));
    design.netlist = netlist(&[
        ("VCC", &[(0x101, "R1", "1"), (0x102, "R2", "2")]),
        ("SIG", &[(0x101, "R1", "2"), (0x102, "R2", "1")]),
        ("NEW", &[(0x301, "C1", "1")]),
    ]);
    assert_eq!(design.netlist.nets[2].id.0, gnd, "NEW has GND's id");
    let mut list = design.diff();
    assert!(
        list.row(&EcoKey::RenameNet(gnd)).is_none(),
        "{}",
        report_text(&list)
    );
    assert!(list.row(&EcoKey::RemoveNet(gnd)).is_some());
    let add = list
        .row(&EcoKey::AddNet("NEW".into()))
        .expect("NEW is added");
    assert!(matches!(add.change, EcoChange::AddNet { number, .. } if number != gnd));

    list.set_on(&pad_key(&design.board, "R2", "2"), false);
    execute(&mut design, &list);
    assert_eq!(net_of(&design.board, "R2", "2"), Some("GND"));
    assert_eq!(net_of(&design.board, "C1", "1"), Some("NEW"));
    assert_consistent(&design.board);
}

/// Finding 3: unticking a removal without a refresh keeps the net its pads
/// hold, so no pad names a net the table dropped.
#[test]
fn a_net_removal_needs_the_footprint_removal_that_took_its_pads() {
    let mut design = synced();
    design.parts[1].on_board = false;
    design
        .netlist
        .nets
        .iter_mut()
        .for_each(|n| n.terminals.retain(|t| t.reference != "R2"));
    design.netlist.nets.retain(|n| !n.terminals.is_empty());
    let gnd = number_of(&design.board, "GND");
    let mut list = design.diff();
    let remove_fp = EcoKey::RemoveFootprint(u(0xa2));
    assert!(list.row(&remove_fp).is_some_and(|r| r.on));
    let remove_net = list.row(&EcoKey::RemoveNet(gnd)).expect("GND goes").clone();
    assert!(list.applies(&remove_net));

    list.set_on(&remove_fp, false);
    assert!(!list.applies(&remove_net), "the removal needs R2's removal");
    execute(&mut design, &list);
    assert_eq!(net_of(&design.board, "R2", "2"), Some("GND"));
    assert_consistent(&design.board);
}

/// Minor: a blocked row forced on (`on` is public) is still never lowered.
#[test]
fn a_blocked_row_is_never_lowered_even_when_ticked() {
    let mut design = synced();
    design.parts.push(part(
        "J1",
        &[0x401],
        "conn",
        Err(FootprintResolveError::NoFootprint),
    ));
    let mut list = design.diff();
    let row = list
        .rows
        .iter_mut()
        .find(|r| r.blocked.is_some())
        .expect("J1's add is blocked");
    row.on = true;
    let row = row.clone();
    assert!(!list.applies(&row));
    assert!(lower(&list, &design.board).is_empty());
}

/// Minor: a plated sketch hole on GND keeps GND in the table after its last
/// pad leaves it.
#[test]
fn a_sketch_hole_keeps_its_net() {
    let mut design = synced();
    let gnd = number_of(&design.board, "GND");
    design.board.sketch = Some(BoardSketch {
        holes: vec![PcbHole {
            uuid: u(0x3001),
            position: Point { x: 2.0, y: 2.0 },
            drill: 3.2,
            plated: true,
            net: Some(gnd),
            unknown_columns: Default::default(),
        }],
        ..Default::default()
    });
    design.netlist = netlist(&[
        ("VCC", &[(0x101, "R1", "1"), (0x102, "R2", "2")]),
        ("SIG", &[(0x101, "R1", "2"), (0x102, "R2", "1")]),
    ]);
    let list = design.diff();
    assert!(
        list.row(&EcoKey::RemoveNet(gnd)).is_none(),
        "{}",
        report_text(&list)
    );
    execute(&mut design, &list);
    assert!(design.board.nets.iter().any(|n| n.number == gnd));
}

/// Review N1: a part whose row no longer binds a footprint, matched to a
/// placed footprint built from a library footprint, keeps that footprint's
/// pads out of net sync: its pin map may differ from 1:1.
#[test]
fn a_part_binding_no_footprint_keeps_a_library_footprints_pads() {
    let mut design = synced();
    assert!(
        design
            .board
            .footprints
            .iter()
            .all(|f| f.library_ref.is_some()),
        "the synced footprints are built from the library"
    );
    design.parts[0].footprint = Err(FootprintResolveError::NoFootprint);
    design.netlist = swapped_r1();
    let list = design.diff();
    assert_eq!(pad_rows_of(&list, 0xa1), 0, "{}", report_text(&list));
    assert!(
        list.notes.iter().any(
            |n| matches!(n, EcoNote::FootprintUnresolved { footprint, .. } if *footprint == u(0xa1))
        ),
        "{}",
        report_text(&list)
    );
}

// #4260: an unlabelled net whose only pin is on a footprint the sync leaves
// alone gets no board net, so Update PCB converges.

/// U1, whose footprint cannot be resolved, has one pin, pin 4, on the
/// unlabelled `N$1`; its pad is on the board net `NC_U1_4`.
fn unconnected_pin() -> Design {
    let mut board = board(vec![board_fp(
        0xa1,
        "U1",
        "",
        &[0x101],
        &resolved("SOIC", 0x804, "1.0.0", &["4"]),
        (10.0, 10.0),
    )]);
    board.nets = vec![signex_types::pcb::NetDef {
        number: 1,
        name: "NC_U1_4".into(),
    }];
    board.footprints[0].pads[0].net = Some(signex_types::pcb::PadNet {
        number: 1,
        name: "NC_U1_4".into(),
    });
    let unresolved = Err(FootprintResolveError::NotFound {
        library: u(LIB),
        footprint: u(0x804),
        version: "1.0.0".into(),
    });
    let parts = vec![part("U1", &[0x101], "", unresolved)];
    Design::new(board, parts, netlist(&[("N$1", &[(0x101, "U1", "4")])]))
}

fn unresolved_notes(list: &EcoChangeList) -> usize {
    (list.notes.iter())
        .filter(|n| matches!(n, EcoNote::FootprintUnresolved { .. }))
        .count()
}

/// Check, Update PCB, check, three times: nothing is listed or applied in
/// any pass, the update-PCB half of the report is empty (the fixture has no
/// sheets for a back list), the pad keeps `NC_U1_4`, and the unresolved
/// part is the one note (no net note beside it) each pass.
#[test]
fn update_pcb_leaves_no_difference_on_a_board_with_an_unconnected_pin() {
    let mut design = unconnected_pin();
    for pass in 1..=3 {
        let list = design.diff();
        assert!(list.rows.is_empty(), "pass {pass}: {}", report_text(&list));
        assert_eq!(unresolved_notes(&list), 1, "pass {pass}");
        assert!(
            !list.notes.iter().any(|n| matches!(n, EcoNote::Net(_))),
            "pass {pass}: {}",
            report_text(&list)
        );
        let report = compare(&list, &BackChangeList::default());
        assert!(report.rows.is_empty(), "pass {pass}: {:?}", report.rows);
        execute(&mut design, &list);
        assert!(design.diff().rows.is_empty(), "pass {pass}: checked after");
        assert_eq!(net_of(&design.board, "U1", "4"), Some("NC_U1_4"));
        let nets: Vec<&str> = design.board.nets.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(nets, ["NC_U1_4"], "pass {pass}: no empty net is added");
    }
}

/// A board an earlier build left with the empty `N$1` it kept re-adding:
/// one Update PCB removes it, and the next pass has nothing to apply.
#[test]
fn an_empty_auto_named_net_left_by_earlier_passes_goes_once() {
    let mut design = unconnected_pin();
    design.board.nets.push(signex_types::pcb::NetDef {
        number: 7,
        name: "N$1".into(),
    });
    let list = design.diff();
    assert!(
        list.row(&EcoKey::RemoveNet(7)).is_some(),
        "{}",
        report_text(&list)
    );
    assert_eq!(list.rows.len(), 1, "{}", report_text(&list));
    execute(&mut design, &list);
    assert!(design.diff().rows.is_empty());
    assert_eq!(net_of(&design.board, "U1", "4"), Some("NC_U1_4"));
}

/// On a resolvable board an unlabelled net still gets its board net under
/// its auto name, as before.
#[test]
fn a_resolvable_unlabelled_net_still_syncs() {
    let mut design = Design::new(
        placed(),
        parts(),
        netlist(&[
            ("VCC", &[(0x101, "R1", "1")]),
            ("SIG", &[(0x101, "R1", "2"), (0x102, "R2", "1")]),
            ("N$3", &[(0x102, "R2", "2")]),
        ]),
    );
    let list = design.diff();
    assert!(list.row(&EcoKey::AddNet("N$3".into())).is_some());
    execute(&mut design, &list);
    assert_eq!(net_of(&design.board, "R2", "2"), Some("N$3"));
    assert!(design.diff().rows.is_empty());
    assert_consistent(&design.board);
}

#[test]
fn rev4369_a_two_pin_net_between_unresolved_parts_is_not_a_match() {
    let fp = |id, name: &str, unit, pin: &str, x| {
        board_fp(
            id,
            name,
            "",
            &[unit],
            &resolved("SOIC", 0x804, "1.0.0", &[pin]),
            (x, 10.0),
        )
    };
    let mut b = board(vec![
        fp(0xa1, "U1", 0x101, "4", 10.0),
        fp(0xa2, "U2", 0x102, "5", 30.0),
    ]);
    for (i, name) in ["NC_U1_4", "NC_U2_5"].into_iter().enumerate() {
        let number = i as u32 + 1;
        b.nets.push(signex_types::pcb::NetDef {
            number,
            name: name.into(),
        });
        b.footprints[i].pads[0].net = Some(signex_types::pcb::PadNet {
            number,
            name: name.into(),
        });
    }
    let lost = || {
        Err(FootprintResolveError::NotFound {
            library: u(LIB),
            footprint: u(0x804),
            version: "1.0.0".into(),
        })
    };
    let design = Design::new(
        b,
        vec![
            part("U1", &[0x101], "", lost()),
            part("U2", &[0x102], "", lost()),
        ],
        netlist(&[("N$1", &[(0x101, "U1", "4"), (0x102, "U2", "5")])]),
    );
    let list = design.diff();
    println!("rows {} notes {}", list.rows.len(), list.notes.len());
    assert!(!list.rows.is_empty(), "no row: {}", report_text(&list));
}
