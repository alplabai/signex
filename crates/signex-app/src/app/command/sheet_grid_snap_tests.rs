//! #2874: an operand placement (agent or CLI) snaps to the grid of the sheet
//! it edits, with snapping and hotspot capture always on; the person's view
//! grid, snap and Shift+E settings play no part. The sheet here names no
//! grid, so it is on the default 1.27 mm grid.

use signex_i18n::RenderTranslatable;
use signex_types::schematic::{Point, SchematicSheet, Wire};

use super::queries::tests::path;
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::keymap::AppCommandId;

const FILE: &str = "grid-2874.snxsch";
/// An off-grid wire end on the sheet: a hotspot.
const END: (f64, f64) = (51.1, 50.9);
/// A hair off `END`, inside the capture radius of the 1.27 mm grid.
const NEAR_END: (f64, f64) = (51.25, 51.0);

/// One sheet holding an upright wire from `END`, the person on it with
/// snapping and Shift+E on at the default grid.
fn app() -> Signex {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::from_u128(2874),
        paper_size: "A4".into(),
        wires: vec![Wire {
            uuid: uuid::Uuid::from_u128(2875),
            start: Point::new(END.0, END.1),
            end: Point::new(END.0, END.1 - 10.0),
            ..Default::default()
        }],
        ..Default::default()
    };
    fixture::add_sheet_with(&mut app, &path(FILE), sheet);
    app.document_state.mark_document_clean(&path(FILE));
    fixture::activate(&mut app, &path(FILE));
    app.ui_state.snap_enabled = true;
    app.ui_state.snap_hotspots = true;
    app.ui_state.grid_size_mm = 1.27;
    app
}

fn run(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

fn text_at(app: &mut Signex, at: (f64, f64)) -> CommandOutcome {
    let operands = [format!("at={},{}", at.0, at.1), "text=grid".to_string()];
    run(app, "place_text", &operands)
}

fn wire(app: &mut Signex, start: (f64, f64), end: (f64, f64)) -> CommandOutcome {
    let operands = [
        format!("start={},{}", start.0, start.1),
        format!("end={},{}", end.0, end.1),
    ];
    run(app, "place_wire", &operands)
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn notes(app: &Signex) -> Vec<Point> {
    app.document_state.engines[&path(FILE)]
        .document()
        .text_notes
        .iter()
        .map(|note| note.position)
        .collect()
}

fn wire_count(app: &Signex) -> usize {
    app.document_state.engines[&path(FILE)]
        .document()
        .wires
        .len()
}

#[test]
fn an_agent_placement_snaps_to_the_sheet_grid_while_the_persons_grid_differs() {
    let mut app = app();
    app.ui_state.grid_size_mm = 2.54;
    // On the sheet's 1.27 mm grid, off the person's 2.54 mm one.
    let outcome = text_at(&mut app, (1.27, 1.27));
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert_eq!(notes(&app), vec![Point::new(1.27, 1.27)]);
}

/// The grid asked is that of the sheet `document` names, not of the one shown.
#[test]
fn a_placement_on_a_named_sheet_snaps_to_that_sheets_grid() {
    let named = path("grid-named.snxsch");
    let mut app = app();
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::from_u128(2876),
        paper_size: "A4".into(),
        grid_mm: 1.0,
        ..Default::default()
    };
    fixture::add_sheet_with(&mut app, &named, sheet);
    fixture::activate(&mut app, &path(FILE));
    let place = |app: &mut Signex, at: &str| {
        let operands = [
            format!("document={}", named.display()),
            format!("at={at}"),
            "text=grid".to_string(),
        ];
        run(app, "place_text", &operands)
    };

    let outcome = place(&mut app, "3,3");
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    let reason = refusal(place(&mut app, "1.27,1.27"));
    assert!(reason.contains("lands on 1,1"), "{reason}");

    let placed = &app.document_state.engines[&named].document().text_notes;
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].position, Point::new(3.0, 3.0));
    assert!(notes(&app).is_empty(), "the shown sheet is untouched");
}

#[test]
fn a_point_on_the_persons_grid_but_off_the_sheet_grid_is_refused() {
    let mut app = app();
    app.ui_state.grid_size_mm = 0.635;
    // On the person's 0.635 mm grid, between two points of the sheet's.
    let reason = refusal(text_at(&mut app, (3.175, 3.175)));
    assert!(
        reason.contains("`at` is not where a click lands"),
        "{reason}"
    );
    assert!(notes(&app).is_empty(), "{:?}", notes(&app));
}

#[test]
fn with_the_persons_snapping_off_an_agent_placement_still_snaps_to_the_sheet_grid() {
    let mut app = app();
    app.ui_state.snap_enabled = false;
    let reason = refusal(text_at(&mut app, (1.0, 1.0)));
    assert!(reason.contains("lands on 1.27,1.27"), "{reason}");
    assert!(notes(&app).is_empty(), "{:?}", notes(&app));
    // A point on the sheet grid lands.
    let outcome = text_at(&mut app, (2.54, 2.54));
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert_eq!(notes(&app), vec![Point::new(2.54, 2.54)]);
}

#[test]
fn with_the_persons_hotspots_off_an_agent_wire_still_captures_a_hotspot() {
    for snap_enabled in [true, false] {
        let mut app = app();
        app.ui_state.snap_enabled = snap_enabled;
        app.ui_state.snap_hotspots = false;
        let reason = refusal(wire(&mut app, NEAR_END, (60.96, 50.8)));
        assert!(
            reason.contains(&format!("lands on {},{}", END.0, END.1)),
            "snap {snap_enabled}: {reason}"
        );
        assert_eq!(wire_count(&app), 1, "snap {snap_enabled}");
    }
}
