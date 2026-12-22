//! [`GripMove::onto`] for each kind with grips: what the drag changed lands
//! on the object as it is now, anything else it holds stays, and the drop is
//! cancelled when another edit touched what the drag changes, turned the
//! object, or left a merge its grips never leave.

use signex_types::schematic::{
    ChildSheet, CurveShape, FillType, HarnessConnector, HarnessEntry, Point, SchCurve,
    SchDirective, SchDrawing,
};

use super::{DropCancelled, GripMove};

fn id(n: u128) -> uuid::Uuid {
    uuid::Uuid::from_u128(n)
}

fn connector(rotation: f64) -> HarnessConnector {
    HarnessConnector {
        uuid: id(1),
        harness_type: "SPI_BUS".into(),
        position: Point::new(40.0, 40.0),
        width: 10.0,
        entry_pitch: 2.54,
        rotation,
        entries: vec![HarnessEntry {
            uuid: id(2),
            name: "SCK".into(),
        }],
        locked: false,
    }
}

/// The connector's tip dragged out: 5 mm wider, its top-left kept.
fn widened(from: &HarnessConnector) -> GripMove<HarnessConnector> {
    let mut now = from.clone();
    now.width += 5.0;
    GripMove {
        from: from.clone(),
        now,
    }
}

#[test]
fn a_connector_drop_lands_its_width_and_keeps_another_edit() {
    let from = connector(0.0);
    let mut current = from.clone();
    current.harness_type = "I2C_BUS".into();
    current.position = Point::new(42.0, 40.0);

    let out = widened(&from).onto(Some(&current)).expect("applied");

    assert_eq!(out.width, 15.0, "the dragged width lands");
    assert_eq!(out.harness_type, "I2C_BUS", "the other edit stays");
    assert_eq!(
        out.position,
        Point::new(42.0, 40.0),
        "an untouched coordinate stays"
    );
}

/// The grips resize along the tip direction the rotation sets: a width
/// dragged on a connector facing right means another box on one turned
/// since.
#[test]
fn a_connector_turned_meanwhile_cancels_the_drop() {
    let from = connector(0.0);
    let current = connector(90.0);

    let out = widened(&from).onto(Some(&current));

    assert_eq!(out, Err(DropCancelled::Changed));
}

#[test]
fn a_connector_gone_cancels_the_drop() {
    let from = connector(0.0);
    assert_eq!(widened(&from).onto(None), Err(DropCancelled::Gone));
}

fn sheet_symbol(position: Point, size: (f64, f64)) -> ChildSheet {
    ChildSheet {
        uuid: id(3),
        name: "Power".into(),
        filename: "power.snxsch".into(),
        position,
        size,
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
    }
}

/// The right edge dragged out: the width changes, the top-left does not.
fn wider_symbol() -> GripMove<ChildSheet> {
    GripMove {
        from: sheet_symbol(Point::new(10.0, 10.0), (20.0, 15.0)),
        now: sheet_symbol(Point::new(10.0, 10.0), (25.0, 15.0)),
    }
}

#[test]
fn a_sheet_symbol_drop_keeps_a_move_made_meanwhile() {
    let mut current = sheet_symbol(Point::new(30.0, 12.0), (20.0, 15.0));
    current.name = "Supply".into();

    let out = wider_symbol().onto(Some(&current)).expect("applied");

    assert_eq!(out.position, Point::new(30.0, 12.0), "the move stays");
    assert_eq!(out.size, (25.0, 15.0), "the dragged width lands");
    assert_eq!(out.name, "Supply", "the rename stays");
}

#[test]
fn a_sheet_symbol_resized_meanwhile_cancels_the_drop() {
    let current = sheet_symbol(Point::new(10.0, 10.0), (22.0, 15.0));
    assert_eq!(
        wider_symbol().onto(Some(&current)),
        Err(DropCancelled::Changed)
    );
}

fn mask(start: Point, end: Point) -> SchDirective {
    SchDirective::CompileMask {
        uuid: id(4),
        start,
        end,
    }
}

/// The end corner's x dragged from 10 to 5.
fn narrower_mask() -> GripMove<SchDirective> {
    GripMove {
        from: mask(Point::new(0.0, 0.0), Point::new(10.0, 10.0)),
        now: mask(Point::new(0.0, 0.0), Point::new(5.0, 10.0)),
    }
}

#[test]
fn a_region_drop_keeps_the_corner_another_edit_moved() {
    let current = mask(Point::new(2.0, 1.0), Point::new(10.0, 10.0));

    let out = narrower_mask().onto(Some(&current)).expect("applied");

    assert_eq!(out, mask(Point::new(2.0, 1.0), Point::new(5.0, 10.0)));
}

#[test]
fn a_region_drop_whose_corner_moved_meanwhile_is_cancelled() {
    let current = mask(Point::new(0.0, 0.0), Point::new(12.0, 10.0));
    assert_eq!(
        narrower_mask().onto(Some(&current)),
        Err(DropCancelled::Changed)
    );
}

/// Another edit moved the start corner to x = 5, where the drag leaves the
/// end corner: the merge would be a region with no width, which a box grip
/// never leaves.
#[test]
fn a_region_merge_with_no_width_is_cancelled() {
    let current = mask(Point::new(5.0, 0.0), Point::new(10.0, 10.0));
    assert_eq!(
        narrower_mask().onto(Some(&current)),
        Err(DropCancelled::Changed)
    );
}

fn rect(start: Point, end: Point) -> SchDrawing {
    SchDrawing::Rect {
        uuid: id(5),
        start,
        end,
        width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    }
}

#[test]
fn a_rectangle_merge_with_no_height_is_cancelled() {
    let moved = GripMove {
        from: rect(Point::new(0.0, 0.0), Point::new(10.0, 10.0)),
        now: rect(Point::new(0.0, 0.0), Point::new(10.0, 4.0)),
    };
    let current = rect(Point::new(0.0, 4.0), Point::new(10.0, 10.0));
    assert_eq!(moved.onto(Some(&current)), Err(DropCancelled::Changed));
}

/// A rectangle stored with no width (from a file or an import): its top
/// grip dragged up moves the top edge, and the drop lands; the merge did
/// not take the width away.
#[test]
fn a_rectangle_stored_with_no_width_still_takes_a_height_drag() {
    let from = rect(Point::new(5.0, 0.0), Point::new(5.0, 10.0));
    let moved = GripMove {
        from: from.clone(),
        now: rect(Point::new(5.0, -4.0), Point::new(5.0, 10.0)),
    };

    let out = moved.onto(Some(&from)).expect("applied");

    assert_eq!(out, rect(Point::new(5.0, -4.0), Point::new(5.0, 10.0)));
}

fn round_rect(to: Point, corner_radius: f64) -> SchDrawing {
    let shape = CurveShape::RoundRect {
        from: Point::new(0.0, 0.0),
        to,
        corner_radius,
    };
    SchDrawing::Curve(SchCurve::new(id(6), shape, 0.0))
}

/// The radius grip dragged to 5 mm, half the 10 mm short side; meanwhile
/// another edit made the box 4 mm high, where the radius is at most 2 mm.
#[test]
fn a_round_rectangle_merge_past_the_largest_radius_is_cancelled() {
    let moved = GripMove {
        from: round_rect(Point::new(20.0, 10.0), 2.0),
        now: round_rect(Point::new(20.0, 10.0), 5.0),
    };
    let current = round_rect(Point::new(20.0, 4.0), 2.0);
    assert_eq!(moved.onto(Some(&current)), Err(DropCancelled::Changed));
}

/// The same drag over a box that still takes the radius lands.
#[test]
fn a_round_rectangle_merge_within_the_largest_radius_lands() {
    let moved = GripMove {
        from: round_rect(Point::new(20.0, 10.0), 2.0),
        now: round_rect(Point::new(20.0, 10.0), 5.0),
    };
    let current = round_rect(Point::new(24.0, 10.0), 2.0);
    let out = moved.onto(Some(&current)).expect("applied");
    assert_eq!(out, round_rect(Point::new(24.0, 10.0), 5.0));
}
