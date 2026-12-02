//! #3333: the via protection words of #2576 against the published
//! specifications: the Gerber layer format (rev. 2026.05, drill
//! `.AperFunction`) and XNC (rev. 2021.11) for the drill file, the
//! IPC-2581C schema for the `Set`, ODB++ 8.1 for `misc/userattr`. See
//! `docs/FABRICATION_OUTPUTS.md`, "Via protection".

use signex_types::pcb::{PcbBoard, ViaAttributes};
use signex_types::pcb_via_protection::Ipc4761;

use super::fixture::{fixture_board, p};
use super::pockets::pocketed;
use super::{FabExtras, file, generated};
use crate::fab::drill::x2_ipc4761;

/// The `ViaDrill` IPC-4761 field values the Gerber specification lists.
const GERBER_VIA_DRILL: [&str; 12] = [
    "Ia", "Ib", "IIa", "IIb", "IIIa", "IIIb", "IVa", "IVb", "V", "VI", "VII", "None",
];

/// `board` with one more through via of the fixture's drill per type.
fn with_vias(mut board: PcbBoard, classes: &[Ipc4761]) -> PcbBoard {
    for (i, class) in classes.iter().enumerate() {
        let mut via = board.vias[0].clone();
        via.uuid = uuid::Uuid::from_u128(60 + i as u128);
        via.position = p(17.0 + i as f64, 5.0);
        via.attributes = class
            .preset()
            .expect("the type has settings")
            .applied_to(ViaAttributes::default());
        board.vias.push(via);
    }
    board
}

#[test]
fn every_drill_word_is_one_the_gerber_specification_lists() {
    for class in Ipc4761::ALL {
        if let Some(word) = x2_ipc4761(class) {
            assert!(GERBER_VIA_DRILL.contains(&word), "{class:?}: {word}");
        }
    }
}

#[test]
fn filled_and_covered_vias_write_the_plain_vi_word() {
    let board = with_vias(fixture_board(), &[Ipc4761::VIA, Ipc4761::VIB]);
    let set = generated(&board);
    let pth = file(&set, "fab-pth.drl").expect("plated through file");
    assert_eq!(
        pth.matches("; #@! TA.AperFunction,ViaDrill,VI\nT").count(),
        2,
        "VI-a and VI-b keep a tool each: {pth}"
    );
    assert!(!pth.contains("ViaDrill,VIa"), "{pth}");
    assert!(!pth.contains("ViaDrill,VIb"), "{pth}");
    let table = file(&set, "fab-drill-table.csv").expect("drill table");
    assert!(table.contains(",0.300,1,0,VI-a\n"), "{table}");
    assert!(table.contains(",0.300,1,0,VI-b\n"), "{table}");
}

#[test]
fn the_ipc2581_type_attribute_is_the_first_child_of_its_set() {
    let board = with_vias(fixture_board(), &[Ipc4761::VII]);
    let set = generated(&board);
    let xml = file(&set, "fab-ipc2581.xml").expect("the IPC-2581 file");
    let lines: Vec<&str> = xml.lines().map(str::trim).collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with(r#"<NonstandardAttribute name="IPC-4761""#))
        .expect("the type attribute");
    assert_eq!(lines[at - 1], r#"<Set plate="true">"#, "{xml}");
    assert!(lines[at + 1].starts_with("<Hole "), "{xml}");
}

#[test]
fn the_odb_user_attribute_file_starts_with_one_units_directive() {
    let board = with_vias(pocketed(), &[Ipc4761::VII]);
    let job = super::odb::job(&board, &FabExtras::of_board(&board), "fab");
    let userattr = &job["misc/userattr"];
    assert!(userattr.starts_with("UNITS=MM\nFLOAT {\n"), "{userattr}");
    assert_eq!(userattr.matches("UNITS=").count(), 1, "{userattr}");
    assert!(userattr.contains("\nOPTION {\n"), "{userattr}");
}

#[test]
fn the_odb_option_default_is_an_option_name() {
    let board = with_vias(fixture_board(), &[Ipc4761::VII]);
    let job = super::odb::job(&board, &FabExtras::of_board(&board), "fab");
    let userattr = &job["misc/userattr"];
    assert!(userattr.contains("\nDEF=I-a\n"), "{userattr}");
    assert!(!userattr.contains("\nDEF=0\n"), "{userattr}");
}
