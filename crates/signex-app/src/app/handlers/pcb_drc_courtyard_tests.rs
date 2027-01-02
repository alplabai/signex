//! #4116: a courtyard overlap found by Run DRC names its two parts and how
//! far they overlap in the DRC panel's row, as Messages and `check_drc`
//! word it, from the one measure signex-drc makes.

use serde_json::json;
use signex_drc::ViolationKind;
use signex_types::pcb::{Footprint, PcbBoard};
use uuid::Uuid;

use super::pcb_drc_results_tests::{board_app_with, run_drc};
use crate::app::command::queries::check_drc_tests::drc_serial;
use crate::panels::{CourtyardParts, DrcRow};

/// Part `reference` at (`x`, 0) with a 2 mm square top courtyard, its
/// corner at the part's origin.
fn part(id: u128, reference: &str, x: f64) -> Footprint {
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(id), "reference": reference, "layer": "TopCopper",
        "position": {"x": x, "y": 0.0},
        "graphics": [{
            "graphic_type": "poly", "layer": "TopCourtyard", "width": 0.0,
            "points": [
                {"x": 0.0, "y": 0.0}, {"x": 2.0, "y": 0.0},
                {"x": 2.0, "y": 2.0}, {"x": 0.0, "y": 2.0}
            ]
        }]
    }))
    .expect("footprint")
}

/// C1 and C2, whose courtyards overlap by 0.5 mm in x; no courtyard rule.
fn overlapping() -> PcbBoard {
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.footprints = vec![part(0x3001, "C1", 0.0), part(0x3002, "C2", 1.5)];
    board
}

fn courtyard_row(app: &crate::app::Signex) -> DrcRow {
    let rows = app.pcb_drc_panel().expect("a board in view").rows;
    let mut found = rows
        .into_iter()
        .filter(|row| row.kind == ViolationKind::CourtyardOverlap);
    let row = found.next().expect("a courtyard row");
    assert!(found.next().is_none(), "one overlapping pair is one row");
    row
}

#[test]
fn a_courtyard_row_names_both_parts_and_the_overlap_depth() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app_with(&dir, overlapping());
    run_drc(&mut app);
    let row = courtyard_row(&app);
    assert_eq!(
        row.courtyard,
        Some(CourtyardParts {
            a: "C1".into(),
            b: "C2".into(),
            overlap_mm: "0.500".into(),
            overlaps: true,
        })
    );
    let i18n = signex_i18n::I18n::en_us();
    let (_, detail, _) = crate::panels::drc_row_text(&i18n, &row);
    assert_eq!(
        detail.into_string().replace(['\u{2068}', '\u{2069}'], ""),
        "C1 and C2 overlap by 0.500 mm"
    );
    // The same parts and depth as the Messages line.
    let done = app.document_state.pcb_drc.done_for(&path).expect("ran");
    let board = app.document_state.pcb_board(&path).expect("open");
    let v = &done.report.violations[row.index];
    let line = signex_drc::findings::messages_line(v, Some(board), &done.net_names);
    assert!(
        line.contains("courtyards of C1 and C2 overlap by 0.5 mm"),
        "{line}"
    );
}

/// The row reads the parts and depth the check found, not the board as it
/// is now: C2 moved after the run, to overlap by 0.1 mm, leaves the row at
/// the 0.5 mm its report measured, as the Messages line logged at the run.
#[test]
fn a_courtyard_row_reads_the_depth_its_finding_carries() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app_with(&dir, overlapping());
    run_drc(&mut app);
    let engine = app.document_state.board_engine_mut(&path).expect("open");
    engine
        .execute(signex_engine::pcb::BoardCommand::MoveFootprint {
            footprint: Uuid::from_u128(0x3002),
            to: signex_types::pcb::Point::new(1.9, 0.0),
        })
        .expect("C2 moves");
    let row = courtyard_row(&app);
    let parts = row.courtyard.expect("the two parts");
    assert_eq!(parts.overlap_mm, "0.500", "{parts:?}");
    let done = app.document_state.pcb_drc.done_for(&path).expect("ran");
    let carried = done.report.violations[row.index].courtyard.as_ref();
    assert_eq!(carried.map(|pair| pair.overlap_nm), Some(500_000));
}

/// An overlap under 1 µm still reads as an overlap, by the depth Messages
/// gives, never as two parts that touch.
#[test]
fn a_sub_micron_courtyard_overlap_reads_as_an_overlap() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let mut board = overlapping();
    board.footprints[1].position.x = 1.9996;
    let (mut app, path) = board_app_with(&dir, board);
    run_drc(&mut app);
    let row = courtyard_row(&app);
    let parts = row.courtyard.clone().expect("the two parts");
    assert!(parts.overlaps, "{parts:?}");
    let i18n = signex_i18n::I18n::en_us();
    let (_, detail, _) = crate::panels::drc_row_text(&i18n, &row);
    let detail = detail.into_string().replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(
        detail,
        format!("C1 and C2 overlap by {} mm", parts.overlap_mm)
    );
    let done = app.document_state.pcb_drc.done_for(&path).expect("ran");
    let board = app.document_state.pcb_board(&path).expect("open");
    let v = &done.report.violations[row.index];
    let line = signex_drc::findings::messages_line(v, Some(board), &done.net_names);
    let words = format!("courtyards of C1 and C2 overlap by {} mm", parts.overlap_mm);
    assert!(line.contains(&words), "{line} / {detail}");
}
