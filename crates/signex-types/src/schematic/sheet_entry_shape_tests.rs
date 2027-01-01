//! #4073: a plain sheet entry's tab sits across the edge it is on, points by
//! its direction, and its name is inside the symbol past the tab.

use super::*;

/// The issue's sheet symbol: 241.3,33.02 to 271.78,66.04.
fn sheet() -> ChildSheet {
    ChildSheet {
        uuid: uuid::Uuid::from_u128(1),
        name: "Child".into(),
        filename: "child.snxsch".into(),
        position: Point::new(241.3, 33.02),
        size: (30.48, 33.02),
        stroke_width: 0.0,
        fill: Default::default(),
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    }
}

fn pin(at: Point, direction: &str) -> SheetPin {
    SheetPin {
        uuid: uuid::Uuid::from_u128(2),
        name: "RESET".into(),
        direction: direction.into(),
        position: at,
        rotation: 0.0,
        auto_generated: false,
        user_moved: false,
        font: Default::default(),
    }
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

#[test]
fn an_input_on_the_left_edge_points_into_the_symbol_with_its_name_past_it() {
    let at = Point::new(241.3, 58.42);
    let shape = sheet_entry_shape(&sheet(), &pin(at, "input"));
    assert_eq!(shape.edge, SheetEdge::Left);
    let tip = Point::new(at.x + PLAIN_SHEET_ENTRY_TAB_LENGTH_MM, at.y);
    assert!(shape.outline.iter().any(|p| close(*p, tip)), "{shape:?}");
    assert!(
        shape.outline.iter().all(|p| p.x >= at.x - 1e-9),
        "the tab is inside the symbol: {shape:?}"
    );
    assert!(shape.name_at.x > tip.x && close(Point::new(shape.name_at.x, at.y), shape.name_at));
    assert_eq!(
        (shape.name_rotation_deg, shape.name_h_align),
        (0.0, HAlign::Left)
    );
}

#[test]
fn an_output_points_out_of_the_symbol_at_the_edge() {
    let at = Point::new(271.78, 40.64);
    let shape = sheet_entry_shape(&sheet(), &pin(at, "output"));
    assert_eq!(shape.edge, SheetEdge::Right);
    assert!(shape.outline.iter().any(|p| close(*p, at)), "{shape:?}");
    assert!(
        shape.outline.iter().all(|p| p.x <= at.x + 1e-9),
        "{shape:?}"
    );
    assert_eq!(shape.name_h_align, HAlign::Right);
    assert!(shape.name_at.x < at.x - PLAIN_SHEET_ENTRY_TAB_LENGTH_MM);
}

#[test]
fn each_direction_has_its_own_outline() {
    let at = Point::new(241.3, 50.8);
    let corners = |d: &str| sheet_entry_shape(&sheet(), &pin(at, d)).outline.len();
    assert_eq!(corners("input"), 5);
    assert_eq!(corners("output"), 5);
    assert_eq!(corners("bidirectional"), 6);
    assert_eq!(corners("passive"), 4);
    assert_eq!(corners(""), 4);
    let input = sheet_entry_shape(&sheet(), &pin(at, "input")).outline;
    let output = sheet_entry_shape(&sheet(), &pin(at, "output")).outline;
    assert_ne!(input, output);
}

#[test]
fn top_and_bottom_entries_read_bottom_to_top_inside_the_symbol() {
    let top = Point::new(254.0, 33.02);
    let shape = sheet_entry_shape(&sheet(), &pin(top, "passive"));
    assert_eq!(shape.edge, SheetEdge::Top);
    assert!(shape.outline.iter().all(|p| p.y >= top.y - 1e-9));
    assert_eq!(
        (shape.name_rotation_deg, shape.name_h_align),
        (-90.0, HAlign::Right)
    );
    let bottom = Point::new(254.0, 66.04);
    let shape = sheet_entry_shape(&sheet(), &pin(bottom, "passive"));
    assert_eq!(shape.edge, SheetEdge::Bottom);
    assert!(shape.outline.iter().all(|p| p.y <= bottom.y + 1e-9));
    assert_eq!(shape.name_h_align, HAlign::Left);
}
