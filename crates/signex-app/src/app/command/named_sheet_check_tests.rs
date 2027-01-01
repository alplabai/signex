//! The checks and defaults the sheet edits share answer for the sheet they
//! are told, here one behind the sheet in view (#2326).

use std::path::Path;

use signex_engine::Command;
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, Wire};
use uuid::Uuid;

use super::queries::tests::path;
use super::wire_run_tests::{part, resistor};
use crate::app::Signex;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};

const IN_VIEW: &str = "a.snxsch";
const BEHIND: &str = "b.snxsch";

/// A sheet on the grid `grid_mm` with a resistor R1 at `(at, at)`.
fn sheet(grid_mm: f64, at: f64) -> SchematicSheet {
    let mut sheet = SchematicSheet {
        grid_mm,
        symbols: vec![part("R1", Point::new(at, at))],
        ..Default::default()
    };
    sheet.lib_symbols.insert("R".into(), resistor());
    sheet
}

/// `a` in view on a 1.27 mm grid, R1 at 25.4; `b` behind it on a 0.5 mm grid,
/// R1 at 60.
fn two_sheets() -> Signex {
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &path(BEHIND), sheet(0.5, 60.0));
    add_sheet_with(&mut app, &path(IN_VIEW), sheet(1.27, 25.4));
    assert_eq!(app.document_state.active_path, Some(path(IN_VIEW)));
    app
}

fn at(x: f64, y: f64) -> OperandValues {
    OperandValues::from([("at".to_string(), OperandValue::Point(x, y))])
}

#[test]
fn a_point_is_judged_on_the_grid_of_the_sheet_named() {
    let app = two_sheets();
    let docs = &app.document_state;
    let call = app.call_context(());
    let point = |file: &str, x: f64| docs.grid_point(&call, &path(file), &at(x, 0.0), "at");

    // 50.8 is on the 1.27 mm grid only, 50.5 on the 0.5 mm one only.
    assert_eq!(point(IN_VIEW, 50.8), Ok(Point::new(50.8, 0.0)));
    assert_eq!(point(BEHIND, 50.5), Ok(Point::new(50.5, 0.0)));
    let off = point(BEHIND, 50.8).expect_err("off the grid of `b`");
    assert!(off.contains("the 0.5 mm grid"), "{off}");
    let off = point(IN_VIEW, 50.5).expect_err("off the grid of `a`");
    assert!(off.contains("the 1.27 mm grid"), "{off}");
}

#[test]
fn a_pin_and_what_lies_on_it_are_those_of_the_sheet_named() {
    let app = two_sheets();
    let docs = &app.document_state;
    let call = app.call_context(());
    for (file, origin) in [(IN_VIEW, 25.4), (BEHIND, 60.0)] {
        let sheet = path(file);
        let tip = docs.pin_ref_tip(&call, &sheet, "R1", "2").expect("a pin");
        assert!((tip.x - (origin + 3.81)).abs() < 1e-6, "{file}: {tip:?}");

        let (x, _) = docs.snap_wire_on_sheet(&sheet, tip.x + 0.1, tip.y);
        assert!((x - tip.x).abs() < 1e-6, "{file}: a wire is caught at {x}");

        let symbol = part("R2", Point::new(origin, origin));
        let on_r1 = [Command::PlaceSymbol { symbol }];
        let refused = docs.refuse_contacts(&sheet, &on_r1, "part");
        assert!(refused.is_err(), "{file}: R2 is on R1's pins");
        let other = path(if file == IN_VIEW { BEHIND } else { IN_VIEW });
        assert_eq!(docs.refuse_contacts(&other, &on_r1, "part"), Ok(()));
    }
}

#[test]
fn a_port_on_a_pin_needs_a_wire_on_the_sheet_named() {
    let mut app = two_sheets();
    let call = app.call_context(());
    let behind = path(BEHIND);
    let docs = &app.document_state;
    let tip = docs.pin_ref_tip(&call, &behind, "R1", "2").expect("a pin");
    let mut wired = sheet(0.5, 60.0);
    wired.wires.push(Wire {
        uuid: Uuid::now_v7(),
        start: tip,
        end: Point::new(tip.x + 10.0, tip.y),
        ..Default::default()
    });
    open_with(&mut app.document_state, &behind, wired);
    let pin = OperandValue::PinRef {
        designator: "R1".into(),
        pin: "2".into(),
    };
    let on_pin = OperandValues::from([("at".to_string(), pin)]);
    let docs = &app.document_state;
    let judged = |sheet: &Path| docs.refuse_unconnected_pin(sheet, &on_pin, tip, "power port");

    assert_eq!(judged(&behind), Ok(()));
    assert!(judged(&path(IN_VIEW)).is_err(), "nothing is wired there");
}

/// A sheet of a project behind a loose one in view: its names and its text go
/// by the project, those of the loose one by none.
#[test]
fn the_project_is_that_of_the_sheet_named() {
    let mut app = app_workspace("/w", &["root.snxsch"]);
    let (root, loose) = (Path::new("/w/root.snxsch"), path("loose.snxsch"));
    let docs = &mut app.document_state;
    open_with(docs, root, SchematicSheet::default());
    open_with(docs, &loose, SchematicSheet::default());
    docs.active_path = Some(loose.clone());
    let defaults = &mut docs.projects[0].data.schematic_defaults;
    defaults.text_size_pt = Some(20.0);
    let project_mm = docs.schematic_defaults_for(root).placed_text_mm();
    let loose_mm = docs.schematic_defaults_for(&loose).placed_text_mm();
    assert_ne!(project_mm, loose_mm);

    for (sheet, size) in [(root, project_mm), (loose.as_path(), loose_mm)] {
        let origin = Point::new(0.0, 0.0);
        let note = docs.text_note_from_defaults(Some(sheet), Uuid::nil(), origin, "T".into());
        assert_eq!(note.font_size, size, "{sheet:?}");
        let (kind, shape) = (LabelType::Net, String::new());
        let label = docs.label_spec_from_defaults(Some(sheet), kind, shape, "N".into());
        assert_eq!(label.font_size_mm, size, "{sheet:?}");
    }

    let at = Point::new(0.0, 0.0);
    let named = SchematicSheet {
        labels: vec![Label::new("GND", at, LabelType::Global)],
        ..Default::default()
    };
    assert!(docs.project_judges_names(root, &named, &[at]));
    assert!(!docs.project_judges_names(&loose, &named, &[at]));
}
