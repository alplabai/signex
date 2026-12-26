//! #4244: a footprint row that takes another library version says how many
//! pad numbers move, in the footprint's own frame to the micrometre: the
//! stock SOIC-8 from 0.0.1 to 0.0.2 moves all eight. A version that keeps
//! every pad's place says nothing; a pad added or removed counts as moving;
//! a change to another footprint is not counted.

use signex_types::part::ResolvedFootprint;
use signex_types::pcb::Point;

use super::fixture::*;
use super::*;

const SOIC8: u128 = 0x508;

/// The stock SOIC-8 as its 0.0.1 file drew it, mirrored.
const SOIC8_0_0_1: [(&str, f64, f64); 8] = [
    ("1", -2.7, 1.905),
    ("2", -2.7, 0.635),
    ("3", -2.7, -0.635),
    ("4", -2.7, -1.905),
    ("5", 2.7, -1.905),
    ("6", 2.7, -0.635),
    ("7", 2.7, 0.635),
    ("8", 2.7, 1.905),
];

/// The stock SOIC-8 as 0.0.2 draws it, seen from the top.
const SOIC8_0_0_2: [(&str, f64, f64); 8] = [
    ("1", -2.7, -1.905),
    ("2", -2.7, -0.635),
    ("3", -2.7, 0.635),
    ("4", -2.7, 1.905),
    ("5", 2.7, 1.905),
    ("6", 2.7, 0.635),
    ("7", 2.7, -0.635),
    ("8", 2.7, -1.905),
];

/// Library footprint `fp` named `name` at `version`, with `pads` as
/// `(number, x, y)` in its own frame.
fn land(name: &str, fp: u128, version: &str, pads: &[(&str, f64, f64)]) -> ResolvedFootprint {
    let numbers: Vec<&str> = pads.iter().map(|(number, _, _)| *number).collect();
    let mut land = resolved(name, fp, version, &numbers);
    for (pad, (_, x, y)) in land.footprint.pads.iter_mut().zip(pads) {
        pad.position = Point::new(*x, *y);
    }
    land
}

/// The list for U1 placed from `on_board`, its part now resolving to `to`.
fn list_for(on_board: &ResolvedFootprint, to: ResolvedFootprint) -> EcoChangeList {
    let placed = board_fp(0xa1, "U1", "LM", &[0x201], on_board, (20.0, 10.0));
    let design = Design::new(
        board(vec![placed]),
        vec![part("U1", &[0x201], "LM", Ok(to))],
        netlist(&[]),
    );
    design.diff()
}

/// U1's footprint row: its reason and how many pads move.
fn change_of(list: &EcoChangeList) -> (ChangeReason, usize) {
    let row = list.row(&EcoKey::ChangeFootprint(u(0xa1)));
    match row.map(|row| &row.change) {
        Some(EcoChange::ChangeFootprint {
            reason, moved_pads, ..
        }) => (*reason, *moved_pads),
        other => panic!("U1 has no footprint row: {other:?}"),
    }
}

#[test]
fn an_soic8_row_from_0_0_1_to_0_0_2_says_its_eight_pads_move() {
    let old = land("SOIC-8", SOIC8, "0.0.1", &SOIC8_0_0_1);
    let list = list_for(&old, land("SOIC-8", SOIC8, "0.0.2", &SOIC8_0_0_2));
    assert_eq!(change_of(&list), (ChangeReason::OtherVersion, 8));
    let row = list.row(&EcoKey::ChangeFootprint(u(0xa1))).unwrap();
    assert!(!row.on && !row.default_on, "another version stays unticked");
    let report = report_text(&list);
    assert!(
        report.contains(
            "(other library version); 8 pads move with this version: the copper changes, \
             so a routed board needs rerouting and a new DRC run"
        ),
        "{report}"
    );
}

#[test]
fn a_version_that_keeps_every_pad_place_says_nothing() {
    let placed = land("SOIC-8", SOIC8, "0.0.2", &SOIC8_0_0_2);
    let list = list_for(&placed, land("SOIC-8", SOIC8, "0.0.3", &SOIC8_0_0_2));
    assert_eq!(change_of(&list), (ChangeReason::OtherVersion, 0));
    let report = report_text(&list);
    assert!(report.contains("(other library version)"), "{report}");
    assert!(!report.contains("with this version"), "{report}");
}

#[test]
fn a_pad_under_half_a_micrometre_away_has_not_moved() {
    let placed = land("SOIC-8", SOIC8, "0.0.2", &SOIC8_0_0_2);
    let mut near = SOIC8_0_0_2;
    near[0].1 += 0.0004;
    let list = list_for(&placed, land("SOIC-8", SOIC8, "0.0.3", &near));
    assert_eq!(change_of(&list), (ChangeReason::OtherVersion, 0));
}

#[test]
fn a_pad_added_or_removed_counts_as_moving() {
    let three = [("1", -0.95, 1.0), ("2", 0.95, 1.0), ("3", 0.0, -1.0)];
    let four = [three[0], three[1], three[2], ("4", 0.0, 1.0)];
    let placed = land("SOT-23", 0x23, "1.0.0", &three);

    let added = list_for(&placed, land("SOT-23", 0x23, "1.1.0", &four));
    assert_eq!(change_of(&added), (ChangeReason::OtherVersion, 1));
    let report = report_text(&added);
    assert!(
        report.contains("; 1 pad moves with this version"),
        "{report}"
    );

    let removed = list_for(&placed, land("SOT-23", 0x23, "1.1.0", &three[..2]));
    assert_eq!(change_of(&removed), (ChangeReason::OtherVersion, 1));
}

#[test]
fn a_change_to_another_footprint_counts_no_pad() {
    let old = land("SOIC-8", SOIC8, "0.0.1", &SOIC8_0_0_1);
    let list = list_for(&old, land("MY-SOIC-8", 0x509, "1.0.0", &SOIC8_0_0_2));
    assert_eq!(change_of(&list), (ChangeReason::Footprint, 0));
    assert!(!report_text(&list).contains("with this version"));
}
