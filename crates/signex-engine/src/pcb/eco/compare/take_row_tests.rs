//! #2691 — Update schematic on Missing on board, Extra on board and pin
//! rows: each pairs with its take, offers the choice with what it does, is
//! never a default, keeps a blocked take's reason, and hands the chosen
//! takes to Apply.

use signex_net::PinDetach;
use signex_types::pcb::{PadNet, SymbolLink};
use signex_types::schematic::{InstancePath, LabelType, Point};

use super::super::fixture::*;
use super::*;
use crate::pcb::eco::{
    EcoChange, EcoGroup, EcoRow, PinMove, TakeBlock, TakeChange, TakeKey, TakeList, TakeRow,
};

fn eco_row(key: EcoKey, group: EcoGroup, change: EcoChange) -> EcoRow {
    EcoRow::new(key, group, change, true)
}

fn net(number: u32, name: &str) -> Option<PadNet> {
    Some(PadNet {
        number,
        name: name.into(),
    })
}

fn add_c6() -> EcoRow {
    let footprint = board_fp(0xc6, "C6", "100nF", &[0x301], &r0603(), (0.0, 0.0));
    eco_row(
        EcoKey::AddFootprint {
            sheet: root(),
            part: u(0x301),
        },
        EcoGroup::AddFootprints,
        EcoChange::AddFootprint {
            footprint: Box::new(footprint),
        },
    )
}

fn remove_tp3() -> EcoRow {
    eco_row(
        EcoKey::RemoveFootprint(u(0xa4)),
        EcoGroup::RemoveFootprints,
        EcoChange::RemoveFootprint {
            footprint: u(0xa4),
            reference: "TP3".into(),
        },
    )
}

fn link_r3() -> EcoRow {
    eco_row(
        EcoKey::Link(u(0xa6)),
        EcoGroup::Links,
        EcoChange::Link {
            footprint: u(0xa6),
            reference: "R3".into(),
            link: SymbolLink::new(root(), [u(0x103)]),
        },
    )
}

fn pad_row(fp: u128, reference: &str, from: Option<PadNet>, to: Option<PadNet>) -> EcoRow {
    eco_row(
        EcoKey::PadNet {
            footprint: u(fp),
            pad: u(fp * 0x100),
        },
        EcoGroup::PadNets,
        EcoChange::PadNet {
            footprint: u(fp),
            pad: u(fp * 0x100),
            reference: reference.into(),
            pad_number: "1".into(),
            from,
            to,
            locked: false,
        },
    )
}

fn eco() -> EcoChangeList {
    EcoChangeList {
        revision: 3,
        rows: vec![
            add_c6(),
            remove_tp3(),
            link_r3(),
            eco_row(
                EcoKey::AddNet("VBUS".into()),
                EcoGroup::Nets,
                EcoChange::AddNet {
                    number: 4,
                    name: "VBUS".into(),
                },
            ),
            // Board VIN, schematic VBUS: the pin moves.
            pad_row(0xa7, "C2", net(1, "VIN"), net(4, "VBUS")),
            // No net on the board: the pin is disconnected.
            pad_row(0xa8, "R1", None, net(6, "VOUT_3V3")),
            // A board net the schematic pin lacks: the pin is connected.
            pad_row(0xa9, "U1", net(2, "EN"), None),
        ],
        notes: Vec::new(),
        pad_locks: Vec::new(),
    }
}

fn pin_take(fp: u128, label: Option<&str>, blocked: Option<TakeBlock>) -> TakeRow {
    TakeRow {
        key: TakeKey::PadNet(u(fp * 0x100)),
        change: TakeChange::PadNet(Box::new(PinMove {
            footprint: u(fp),
            sheet: InstancePath::root(),
            unit: u(0x500 + fp),
            pin: "1".into(),
            tip: Point::new(10.16, 10.16),
            outward: (1.0, 0.0),
            detach: PinDetach::default(),
            label: label.map(|text| (LabelType::Net, text.to_string())),
        })),
        blocked,
    }
}

fn add_tp3(value: &str) -> TakeRow {
    TakeRow {
        key: TakeKey::AddPart(u(0xa4)),
        change: TakeChange::AddPart {
            footprint: u(0xa4),
            sheet: root(),
            unit: None,
            reference: "TP3".into(),
            value: value.into(),
            footprint_name: "TP_1mm".into(),
            pads: vec!["1".into()],
        },
        blocked: None,
    }
}

fn takes(tp3_value: &str) -> TakeList {
    TakeList {
        rows: vec![
            add_tp3(tp3_value),
            TakeRow {
                key: TakeKey::RemovePart {
                    sheet: root(),
                    part: u(0x301),
                },
                change: TakeChange::RemovePart {
                    sheet: root(),
                    units: vec![u(0x301)],
                    designator: "C6".into(),
                },
                blocked: None,
            },
            pin_take(0xa7, Some("VIN"), None),
            pin_take(0xa8, None, None),
            pin_take(0xa9, Some("EN"), Some(TakeBlock::PinWired)),
        ],
    }
}

fn report() -> CompareReport {
    let mut report = compare(&eco(), &BackChangeList::default());
    report.attach_takes(takes("TP"));
    report
}

fn row<'a>(report: &'a CompareReport, key: &EcoKey) -> &'a CompareRow {
    report
        .rows
        .iter()
        .find(|r| r.pcb.as_ref() == Some(key))
        .expect("row")
}

fn pad_key(fp: u128) -> EcoKey {
    EcoKey::PadNet {
        footprint: u(fp),
        pad: u(fp * 0x100),
    }
}

#[test]
fn missing_extra_and_pin_rows_offer_update_schematic_with_what_it_does() {
    let report = report();
    let cases = [
        (add_c6().key, CompareAction::RemoveFromSchematic),
        (remove_tp3().key, CompareAction::AddToSchematic),
        (pad_key(0xa7), CompareAction::MovePin),
        (pad_key(0xa8), CompareAction::DisconnectPin),
        (pad_key(0xa9), CompareAction::ConnectPin),
    ];
    for (key, action) in cases {
        let row = row(&report, &key);
        assert!(row.offers(Direction::UpdateSchematic), "{key:?}");
        assert_eq!(
            row.action(Direction::UpdateSchematic),
            Some(action),
            "{key:?}"
        );
    }
    // A link row and a net-table row have no take: no Update schematic.
    for key in [link_r3().key, EcoKey::AddNet("VBUS".into())] {
        assert!(
            !row(&report, &key).offers(Direction::UpdateSchematic),
            "{key:?}"
        );
    }
}

#[test]
fn a_take_is_never_a_default_direction() {
    let before = compare(&eco(), &BackChangeList::default());
    let after = report();
    for (then, now) in before.rows.iter().zip(&after.rows) {
        assert_eq!(then.direction, now.direction, "{:?}", now.object);
    }
    assert_eq!(row(&after, &remove_tp3().key).direction, Direction::Skip);
    assert!(after.chosen_takes().is_empty());
}

#[test]
fn a_blocked_take_keeps_its_reason_and_cannot_be_chosen() {
    let mut report = report();
    let wired = row(&report, &pad_key(0xa9)).clone();
    assert_eq!(
        wired.unavailable(Direction::UpdateSchematic),
        Some(Unavailable::Take(TakeBlock::PinWired))
    );
    assert!(!report.set_direction(&wired.id(), Direction::UpdateSchematic));
    assert_ne!(
        report.row(&wired.id()).unwrap().direction,
        Direction::UpdateSchematic
    );
    let why = unavailable_text(&Unavailable::Take(TakeBlock::PinWired));
    assert!(why.contains("rewire"), "{why}");
    assert!(
        report
            .report_text()
            .contains("    Update schematic blocked: the pin's wire or label"),
        "{}",
        report.report_text()
    );
}

#[test]
fn chosen_takes_go_to_apply_and_a_removal_is_confirmed() {
    let mut report = report();
    let tp3 = row(&report, &remove_tp3().key).id();
    let c6 = row(&report, &add_c6().key).id();
    let moved = row(&report, &pad_key(0xa7)).id();
    for id in [&tp3, &c6, &moved] {
        report.set_direction(id, Direction::UpdateSchematic);
    }
    let chosen: Vec<TakeKey> = report.chosen_takes().into_iter().map(|t| t.key).collect();
    assert_eq!(
        chosen,
        vec![
            TakeKey::RemovePart {
                sheet: root(),
                part: u(0x301)
            },
            TakeKey::AddPart(u(0xa4)),
            TakeKey::PadNet(u(0xa700)),
        ]
    );
    let (eco, back) = report.ticks();
    for key in [remove_tp3().key, add_c6().key, pad_key(0xa7)] {
        assert!(
            !eco.row(&key).expect("listed").on,
            "{key:?} is not sent to the board"
        );
    }
    assert!(back.rows.is_empty());
    assert_eq!(report.counts().to_schematic, 3);
    let deletions: Vec<CompareRowId> = report
        .schematic_deletions()
        .iter()
        .map(|r| r.id())
        .collect();
    assert_eq!(deletions, vec![c6]);
    assert!(report.board_deletions().is_empty());

    let answer = report.answer();
    let rows = answer["differences"].as_array().expect("differences");
    let c6_answer = rows
        .iter()
        .find(|r| r["object"]["designator"] == "C6")
        .expect("C6");
    assert_eq!(c6_answer["removes_from_schematic"], true);
    assert!(
        c6_answer["fixes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["action"] == "remove_from_schematic")
    );
    let text = report.report_text();
    assert!(
        text.contains(
            "TP3: schematic (not in schematic), board TP3 -> Update schematic: Add to schematic"
        ),
        "{text}"
    );
}

#[test]
fn a_command_can_name_update_schematic_on_a_take_row() {
    let mut report = report();
    let token = row(&report, &remove_tp3().key).token();
    report
        .choose(&[(token.clone(), Direction::UpdateSchematic)])
        .expect("a take row allows it");
    assert_eq!(report.chosen_takes().len(), 1);
    let wired = row(&report, &pad_key(0xa9)).token();
    let refused = report
        .choose(&[(wired, Direction::UpdateSchematic)])
        .expect_err("blocked");
    assert!(refused.to_string().contains("rewire"), "{refused}");
}

#[test]
fn a_take_choice_is_kept_while_its_change_is_the_same() {
    let mut previous = report();
    let tp3 = row(&previous, &remove_tp3().key).id();
    previous.set_direction(&tp3, Direction::UpdateSchematic);

    let mut same = compare(&eco(), &BackChangeList::default());
    same.attach_takes(takes("TP"));
    same.keep_choices_from(&previous);
    assert_eq!(
        same.row(&tp3).unwrap().direction,
        Direction::UpdateSchematic
    );

    let mut changed = compare(&eco(), &BackChangeList::default());
    changed.attach_takes(takes("TP-2"));
    changed.keep_choices_from(&previous);
    assert_eq!(changed.row(&tp3).unwrap().direction, Direction::Skip);
}
