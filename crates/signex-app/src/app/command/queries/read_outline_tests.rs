//! `read_document kinds=outline` on a board is refused, and the refusal
//! says where the outline is: `header.outline`, which every read carries.

use signex_types::pcb::Point;

use crate::app::command::queries::tests::{answer, refusal};
use crate::app::handlers::menu::export::tests::app_workspace;

#[test]
fn an_outline_kind_on_a_board_is_refused_naming_the_header_outline() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.outline = vec![
        Point::new(0.0, 0.0),
        Point::new(50.0, 0.0),
        Point::new(50.0, 30.0),
    ];
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    let document = format!("document={}", path.display());

    for kinds in ["kinds=outline", "kinds=footprint,outlines"] {
        let why = refusal(&mut app, "read_document", &[&document, kinds]);
        assert!(why.contains("`header.outline`"), "{kinds}: {why}");
        assert!(
            why.contains("footprint, track, via, zone, graphic, text"),
            "{kinds}: {why}"
        );
    }

    // A pad is no element kind either: the refusal names the footprint's
    // `pads` and the header outline.
    for kinds in ["kinds=pad", "kinds=pads", "kinds=track,pad"] {
        let why = refusal(&mut app, "read_document", &[&document, kinds]);
        assert!(why.contains("`kinds=footprint`"), "{kinds}: {why}");
        assert!(why.contains("`pads`"), "{kinds}: {why}");
        assert!(why.contains("`header.outline`"), "{kinds}: {why}");
    }

    // The header the refusal points to carries the outline on a narrowed read.
    let read = answer(&mut app, "read_document", &[&document, "kinds=footprint"]);
    let outline = read["header"]["outline"].as_array().expect("an outline");
    assert_eq!(outline.len(), 3, "{read}");
}

/// #4107: `kinds=pad` on a board is refused with where pads are read:
/// inside `kinds=footprint`, or one by its reference with `measure_board`;
/// `query_pins` on a board points to the same two.
#[test]
fn a_pad_kind_or_query_pins_on_a_board_points_to_the_board_reads() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    let document = format!("document={}", path.display());

    for kinds in ["kinds=pad", "kinds=footprint,pads"] {
        let why = refusal(&mut app, "read_document", &[&document, kinds]);
        assert!(why.contains("inside `kinds=footprint`"), "{kinds}: {why}");
        assert!(why.contains("measure_board ids="), "{kinds}: {why}");
        assert!(
            why.contains("footprint, track, via, zone, graphic, text"),
            "{kinds}: {why}"
        );
    }
    let designator = "designator=J1";
    let why = refusal(&mut app, "query_pins", &[&document, designator]);
    assert!(why.contains("inside `kinds=footprint`"), "{why}");
    assert!(why.contains("measure_board ids="), "{why}");
}
