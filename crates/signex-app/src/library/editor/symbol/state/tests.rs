//! Tests for symbol-editor interaction state.
use super::*;
use signex_library::Symbol;

#[test]
fn add_pin_assigns_next_number() {
    let mut s = Symbol::empty("test");
    add_pin(&mut s, 0.0, 0.0, PartView::normal(1)); // seed first pin so numbering starts at "1"
    let idx = add_pin(&mut s, 1.0, 1.0, PartView::normal(1));
    assert_eq!(idx, 1);
    assert_eq!(s.pins[1].number, "2");
}

#[test]
fn add_pin_records_active_part() {
    let mut s = Symbol::empty("test");
    let idx = add_pin(&mut s, 0.0, 0.0, PartView::normal(3));
    assert_eq!(s.pins[idx].part_number, 3);
}

#[test]
fn max_part_number_ignores_part_zero() {
    let mut s = Symbol::empty("test");
    add_pin(&mut s, 0.0, 0.0, PartView::normal(0)); // shared
    add_pin(&mut s, 0.0, 0.0, PartView::normal(2));
    add_pin(&mut s, 0.0, 0.0, PartView::normal(4));
    assert_eq!(max_part_number(&s), 4);
}

#[test]
fn max_part_number_defaults_to_one() {
    let s = Symbol::empty("test");
    assert_eq!(max_part_number(&s), 1);
}

#[test]
fn delete_unit_removes_and_renumbers() {
    let mut s = Symbol::empty("test");
    add_pin(&mut s, 0.0, 0.0, PartView::normal(1)); // pin "1" on part 1
    add_pin(&mut s, 1.0, 0.0, PartView::normal(2)); // pin "2" on part 2 (deleted)
    add_pin(&mut s, 2.0, 0.0, PartView::normal(3)); // pin "3" on part 3 (renumbers to 2)
    s.part_count = 3;

    let active = delete_unit(&mut s, 2);

    // Part 3 collapsed down — nothing sits on part 3 any more.
    assert!(s.pins.iter().all(|p| p.part_number != 3));
    // The pin originally scoped to the deleted part 2 is gone.
    assert!(!s.pins.iter().any(|p| p.number == "2"));
    // The pin that WAS on part 3 renumbered down to part 2.
    let renumbered = s
        .pins
        .iter()
        .find(|p| p.number == "3")
        .expect("pin 3 survives");
    assert_eq!(renumbered.part_number, 2);
    assert_eq!(s.part_count, 2);
    assert_eq!(active, 2);
}

#[test]
fn delete_unit_out_of_range_leaves_count_unchanged() {
    // Regression: a stale active_part (e.g. after undoing a New
    // Part) must not silently drop a unit. delete_unit with a part
    // greater than the count is a no-op on part_count.
    let mut s = Symbol::empty("test");
    add_pin(&mut s, 0.0, 0.0, PartView::normal(1)); // populated part 1
    s.part_count = 2; // an empty part 2 exists (no pins on it)

    let active = delete_unit(&mut s, 3); // 3 > count (2)

    assert_eq!(s.part_count, 2, "empty unit must not be dropped");
    assert_eq!(active, 2, "active clamps to the top valid unit");
}

#[test]
fn delete_pin_clears_selection_via_return() {
    let mut s = Symbol::empty("test");
    add_pin(&mut s, 0.0, 0.0, PartView::normal(1)); // first pin
    add_pin(&mut s, 1.0, 1.0, PartView::normal(1)); // second pin
    let new_sel = delete_selected(&mut s, Some(SymbolSelection::Pin(0)));
    assert_eq!(new_sel, Some(None));
    assert_eq!(s.pins.len(), 1);
}

#[test]
fn move_selected_updates_position() {
    let mut s = Symbol::empty("test");
    add_pin(&mut s, 0.0, 0.0, PartView::normal(1));
    move_selected(&mut s, Some(SymbolSelection::Pin(0)), 5.5, -2.0);
    assert_eq!(s.pins[0].position, [5.5, -2.0]);
}

/// Test-local shorthand: default pin grab radius, nothing filtered.
fn hit_test(sym: &Symbol, x: f64, y: f64, active_part: u8) -> Option<SymbolSelection> {
    super::hit_test(
        sym,
        x,
        y,
        1.5,
        PartView::normal(active_part),
        &SymbolSelectionFilter::default(),
    )
}

fn select_in_box(
    sym: &Symbol,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    kind: BoxSelectKind,
    active_part: u8,
) -> Option<SymbolSelection> {
    super::select_in_box(
        sym,
        x0,
        y0,
        x1,
        y1,
        kind,
        PartView::normal(active_part),
        &SymbolSelectionFilter::default(),
    )
}

#[test]
fn hit_test_returns_pin() {
    let mut s = Symbol::empty("test");
    add_pin(&mut s, 3.0, 4.0, PartView::normal(1));
    let sel = hit_test(&s, 3.0, 4.0, 1);
    assert_eq!(sel, Some(SymbolSelection::Pin(0)));
}

#[test]
fn graphic_handle_position_returns_rectangle_corners() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [-2.0, -1.0],
            to: [2.0, 1.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    // TL = (from.x, to.y), BR = (to.x, from.y)
    assert_eq!(
        graphic_handle_position(&s, 0, GraphicHandle::RectCorner(0)),
        Some([-2.0, 1.0])
    );
    assert_eq!(
        graphic_handle_position(&s, 0, GraphicHandle::RectCorner(2)),
        Some([2.0, -1.0])
    );
}

#[test]
fn hit_test_graphic_handle_finds_rectangle_corner() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [10.0, 5.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    // BR corner is at (to.x, from.y) = (10.0, 0.0).
    let selected = Some(SymbolSelection::Graphic(0));
    let hit = hit_test_graphic_handle(
        &s,
        10.0,
        0.0,
        1.5,
        PartView::normal(1),
        &selected,
        &SymbolSelectionFilter::default(),
    );
    assert_eq!(hit, Some((0, GraphicHandle::RectCorner(2))));
}

#[test]
fn move_graphic_handle_moves_line_endpoint() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Line {
            from: [0.0, 0.0],
            to: [5.0, 0.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    move_graphic_handle(&mut s, 0, GraphicHandle::LineEndpoint(1), 7.0, 3.0);
    match &s.graphics[0].kind {
        SymbolGraphicKind::Line { to, .. } => assert_eq!(*to, [7.0, 3.0]),
        _ => panic!("expected Line"),
    }
}

#[test]
fn move_graphic_handle_resizes_circle_radius() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Circle {
            center: [0.0, 0.0],
            radius: 1.0,
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    move_graphic_handle(&mut s, 0, GraphicHandle::CircleRadius, 3.0, 4.0);
    match &s.graphics[0].kind {
        SymbolGraphicKind::Circle { radius, .. } => assert!((*radius - 5.0).abs() < 1e-9),
        _ => panic!("expected Circle"),
    }
}

#[test]
fn hit_test_returns_graphic_inside_rectangle() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [10.0, 5.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    // No pins in empty symbol — graphic hit is unambiguous.
    let hit = hit_test(&s, 5.0, 2.5, 1);
    assert_eq!(hit, Some(SymbolSelection::Graphic(0)));
}

#[test]
fn move_selected_translates_rectangle_by_anchor_delta() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [10.0, 5.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    move_selected(&mut s, Some(SymbolSelection::Graphic(0)), 3.0, 7.0);
    match &s.graphics[0].kind {
        SymbolGraphicKind::Rectangle { from, to } => {
            assert_eq!(*from, [3.0, 7.0]);
            assert_eq!(*to, [13.0, 12.0]);
        }
        _ => panic!("expected Rectangle"),
    }
}

#[test]
fn rotate_selected_rotates_rectangle_clockwise_around_origin() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [1.0, 2.0],
            to: [3.0, 4.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });

    rotate_selected(&mut s, Some(SymbolSelection::Graphic(0)), true);

    match &s.graphics[0].kind {
        SymbolGraphicKind::Rectangle { from, to } => {
            assert_eq!(*from, [2.0, -1.0]);
            assert_eq!(*to, [4.0, -3.0]);
        }
        _ => panic!("expected Rectangle"),
    }
}

#[test]
fn rotate_selected_rotates_pin_orientation_in_place() {
    let mut s = Symbol::empty("test");
    let idx = add_pin(&mut s, 2.0, 1.0, PartView::normal(1));
    s.pins[idx].orientation = PinOrientation::Right;

    rotate_selected(&mut s, Some(SymbolSelection::Pin(idx)), false);

    // Body-end (pivot) was at (2.0 + 2.54, 1.0) = (4.54, 1.0).
    // Tip orbits around it CCW by 90°: new tip = (4.54, -1.54).
    assert_eq!(s.pins[idx].position, [4.54, -1.54]);
    assert_eq!(s.pins[idx].orientation, PinOrientation::Up);
}

#[test]
fn rotate_selected_about_geometry_center_keeps_rectangle_center() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [1.0, 2.0],
            to: [3.0, 4.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });

    rotate_selected_with_pivot(
        &mut s,
        Some(SymbolSelection::Graphic(0)),
        true,
        GraphicRotationPivotMode::GeometryCenter,
    );

    match &s.graphics[0].kind {
        SymbolGraphicKind::Rectangle { from, to } => {
            assert_eq!(*from, [1.0, 4.0]);
            assert_eq!(*to, [3.0, 2.0]);
        }
        _ => panic!("expected Rectangle"),
    }
}

#[test]
fn rotate_selected_about_geometry_center_keeps_text_anchor_fixed() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Text {
            position: [5.0, -7.0],
            content: "R".into(),
            size: 1.0,
            font_family: None,
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });

    rotate_selected_about_geometry_center(&mut s, Some(SymbolSelection::Graphic(0)), false);

    match &s.graphics[0].kind {
        SymbolGraphicKind::Text { position, .. } => {
            assert_eq!(*position, [5.0, -7.0]);
        }
        _ => panic!("expected Text"),
    }
}

#[test]
fn delete_selected_removes_graphic() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Circle {
            center: [0.0, 0.0],
            radius: 1.0,
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    let new_sel = delete_selected(&mut s, Some(SymbolSelection::Graphic(0)));
    assert_eq!(new_sel, Some(None));
    assert!(s.graphics.is_empty());
}

#[test]
fn move_graphic_handle_no_op_for_mismatched_variant() {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Line {
            from: [0.0, 0.0],
            to: [5.0, 0.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    // Asking to move a rectangle corner on a Line — should silently no-op.
    move_graphic_handle(&mut s, 0, GraphicHandle::RectCorner(0), 99.0, 99.0);
    match &s.graphics[0].kind {
        SymbolGraphicKind::Line { from, to } => {
            assert_eq!(*from, [0.0, 0.0]);
            assert_eq!(*to, [5.0, 0.0]);
        }
        _ => panic!("expected Line"),
    }
}

#[test]
fn graphic_on_part_shared_and_scoped() {
    let mut s = Symbol::empty("test");
    // Shared graphic (part 0) — visible on every unit.
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [1.0, 1.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    // Graphic scoped to unit 2.
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [1.0, 1.0],
        },
        stroke_width: 0.15,
        part_number: 2,
        fill: None,
        unfilled: false,
    });

    let shared = &s.graphics[0];
    let scoped = &s.graphics[1];

    // Part 0 is visible regardless of the active unit.
    assert!(graphic_on_part(shared, PartView::normal(1)));
    assert!(graphic_on_part(shared, PartView::normal(2)));
    assert!(graphic_on_part(shared, PartView::normal(5)));

    // A scoped graphic is visible only on its own unit.
    assert!(graphic_on_part(scoped, PartView::normal(2)));
    assert!(!graphic_on_part(scoped, PartView::normal(1)));
    assert!(!graphic_on_part(scoped, PartView::normal(3)));
}

#[test]
fn hit_test_respects_active_part() {
    let mut s = Symbol::empty("test");
    // A rectangle scoped to unit 2, covering the point (5.0, 2.5).
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [10.0, 5.0],
        },
        stroke_width: 0.15,
        part_number: 2,
        fill: None,
        unfilled: false,
    });
    // Hidden on unit 1 — nothing under the point.
    assert_eq!(hit_test(&s, 5.0, 2.5, 1), None);
    // Visible on unit 2 — the graphic is picked up.
    assert!(matches!(
        hit_test(&s, 5.0, 2.5, 2),
        Some(SymbolSelection::Graphic(_))
    ));

    // A shared (part 0) rectangle is hittable on any active unit.
    let mut shared = Symbol::empty("test");
    shared.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [10.0, 5.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    assert!(matches!(
        hit_test(&shared, 5.0, 2.5, 1),
        Some(SymbolSelection::Graphic(_))
    ));
    assert!(matches!(
        hit_test(&shared, 5.0, 2.5, 7),
        Some(SymbolSelection::Graphic(_))
    ));
}

// --- Phase C2 regression tests ------------------------------------------

#[test]
fn delete_unit_prunes_and_renumbers_graphics() {
    let mut s = Symbol::empty("test");
    // Shared body geometry (part 0) — must survive untouched.
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [1.0, 1.0],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    // Distinct `from` per unit so we can identify which rectangle survived.
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [10.0, 10.0],
            to: [11.0, 11.0],
        },
        stroke_width: 0.15,
        part_number: 1,
        fill: None,
        unfilled: false,
    });
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [20.0, 20.0],
            to: [21.0, 21.0],
        },
        stroke_width: 0.15,
        part_number: 2,
        fill: None,
        unfilled: false,
    });
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [30.0, 30.0],
            to: [31.0, 31.0],
        },
        stroke_width: 0.15,
        part_number: 3,
        fill: None,
        unfilled: false,
    });
    s.part_count = 3;

    delete_unit(&mut s, 2);

    // Part 3 collapsed down — no graphic sits on part 3 any more.
    assert!(s.graphics.iter().all(|g| g.part_number != 3));
    // The shared graphic (part 0) is left alone — exactly one remains.
    assert_eq!(s.graphics.iter().filter(|g| g.part_number == 0).count(), 1);
    // The graphic that WAS on part 3 renumbered down to part 2 — identify
    // it by the `from` coordinate that was unique to the old part 3.
    let renumbered = s
        .graphics
        .iter()
        .find(|g| g.part_number == 2)
        .expect("part 3 graphic renumbers down to part 2");
    match &renumbered.kind {
        SymbolGraphicKind::Rectangle { from, .. } => assert_eq!(*from, [30.0, 30.0]),
        _ => panic!("expected Rectangle"),
    }
    // The graphic originally scoped to the deleted part 2 is gone.
    assert!(!s.graphics.iter().any(|g| matches!(
        &g.kind,
        SymbolGraphicKind::Rectangle { from, .. } if *from == [20.0, 20.0]
    )));
    assert_eq!(s.part_count, 2);
}

#[test]
fn hit_test_ignores_other_unit_pin() {
    let mut s = Symbol::empty("test");
    add_pin(&mut s, 3.0, 3.0, PartView::normal(2)); // pin scoped to unit 2

    // Hidden while unit 1 is active — nothing under the cursor.
    assert_eq!(hit_test(&s, 3.0, 3.0, 1), None);
    // Visible on its own unit — the pin is picked up.
    assert!(matches!(
        hit_test(&s, 3.0, 3.0, 2),
        Some(SymbolSelection::Pin(_))
    ));

    // A Part-Zero pin is hittable on any active unit.
    add_pin(&mut s, -3.0, -3.0, PartView::normal(0));
    assert!(matches!(
        hit_test(&s, -3.0, -3.0, 1),
        Some(SymbolSelection::Pin(_))
    ));
}

#[test]
fn select_in_box_all_uses_visible_counts() {
    let mut s = Symbol::empty("test");
    // One pin and one rectangle visible on unit 1.
    add_pin(&mut s, 5.0, 5.0, PartView::normal(1));
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [10.0, 10.0],
        },
        stroke_width: 0.15,
        part_number: 1,
        fill: None,
        unfilled: false,
    });
    // A unit-2 rectangle far away — invisible while unit 1 is active.
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [100.0, 100.0],
            to: [101.0, 101.0],
        },
        stroke_width: 0.15,
        part_number: 2,
        fill: None,
        unfilled: false,
    });
    s.part_count = 2;

    // A box enclosing everything VISIBLE on unit 1 (but not the unit-2
    // rectangle) resolves to `All` — the count is against visible items,
    // not the unfiltered whole-symbol total.
    assert_eq!(
        select_in_box(&s, -1.0, -1.0, 11.0, 11.0, BoxSelectKind::Window, 1),
        Some(SymbolSelection::All)
    );

    // A tight box that fully contains only the pin (not the whole
    // rectangle) is a partial selection — `Multiple`, never `All`.
    match select_in_box(&s, 4.0, 4.0, 6.0, 6.0, BoxSelectKind::Window, 1) {
        Some(SymbolSelection::Multiple {
            pin_indices,
            graphic_indices,
        }) => {
            assert_eq!(pin_indices, vec![0]);
            assert!(graphic_indices.is_empty());
        }
        other => panic!("expected Multiple, got {other:?}"),
    }
}

// --- Polygon graphic coverage --------------------------------------------

fn polygon_symbol(vertices: Vec<[f64; 2]>, fill: Option<[u8; 4]>) -> Symbol {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Polygon { vertices },
        stroke_width: 0.15,
        part_number: 0,
        fill,
        unfilled: false,
    });
    s
}

#[test]
fn polygon_centroid_averages_vertices() {
    let c = polygon_centroid(&[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
    assert_eq!(c, [1.0, 1.0]);
}

/// A rectangle-as-polygon whose top side is densely subdivided into
/// many extra collinear points (mimicking a tessellated arc side from
/// a Join-into-Polygon result) still centres at the true geometric
/// centre — a plain vertex mean would skew toward the densely
/// subdivided side instead.
#[test]
fn polygon_centroid_is_area_weighted_not_skewed_by_a_densely_subdivided_side() {
    let mut vertices = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]];
    // 8 extra collinear points along the top edge (4,4) -> (0,4) — 11
    // vertices total, 8 of them clustered on one side.
    for i in 1..9 {
        let t = i as f64 / 9.0;
        vertices.push([4.0 - 4.0 * t, 4.0]);
    }
    vertices.push([0.0, 4.0]);

    let c = polygon_centroid(&vertices);

    let eps = 1e-9;
    assert!((c[0] - 2.0).abs() < eps, "expected x ≈ 2.0, got {}", c[0]);
    assert!((c[1] - 2.0).abs() < eps, "expected y ≈ 2.0, got {}", c[1]);
}

/// A degenerate ring (~zero signed area — a bowtie) falls back to the
/// plain vertex mean rather than dividing by ~zero.
#[test]
fn polygon_centroid_falls_back_to_vertex_mean_for_a_bowtie() {
    let vertices = [[0.0, 0.0], [1.27, 1.27], [1.27, 0.0], [0.0, 1.27]];
    let c = polygon_centroid(&vertices);
    let expected = [
        (0.0 + 1.27 + 1.27 + 0.0) / 4.0,
        (0.0 + 1.27 + 0.0 + 1.27) / 4.0,
    ];
    let eps = 1e-9;
    assert!((c[0] - expected[0]).abs() < eps);
    assert!((c[1] - expected[1]).abs() < eps);
}

#[test]
fn hit_test_outlined_polygon_hits_edge_band_not_interior() {
    let s = polygon_symbol(vec![[0.0, 0.0], [4.0, 0.0], [2.0, 4.0]], None);
    // Within 0.5mm of the bottom edge (0,0)-(4,0) — a hit.
    assert_eq!(hit_test(&s, 2.0, 0.3, 1), Some(SymbolSelection::Graphic(0)));
    // Geometrically inside the triangle but far (>0.5mm) from every
    // edge — outline-only, unfilled, so this must NOT hit.
    assert_eq!(hit_test(&s, 2.0, 1.5, 1), None);
    // Clearly outside the triangle and far from any edge.
    assert_eq!(hit_test(&s, 20.0, 20.0, 1), None);
}

#[test]
fn hit_test_filled_polygon_hits_interior_and_edge() {
    let s = polygon_symbol(
        vec![[0.0, 0.0], [4.0, 0.0], [2.0, 4.0]],
        Some([200, 60, 60, 255]),
    );
    // Interior point — filled polygons hit via point-in-polygon.
    assert_eq!(hit_test(&s, 2.0, 1.5, 1), Some(SymbolSelection::Graphic(0)));
    // Edge point — filled polygons must ALSO hit the outline band
    // (the outer half of the stroke renders outside the fill).
    assert_eq!(hit_test(&s, 2.0, 0.3, 1), Some(SymbolSelection::Graphic(0)));
    // Outside both the fill and the edge tolerance.
    assert_eq!(hit_test(&s, 20.0, 20.0, 1), None);
}

#[test]
fn hit_test_filled_concave_polygon_excludes_the_notch() {
    // L-shape: union of [0,0]-[4,2] and [0,2]-[2,4], missing the
    // [2,4]x[2,4] corner (the "notch").
    let s = polygon_symbol(
        vec![
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 2.0],
            [2.0, 2.0],
            [2.0, 4.0],
            [0.0, 4.0],
        ],
        Some([200, 60, 60, 255]),
    );
    // Inside the lower arm of the L.
    assert_eq!(hit_test(&s, 1.0, 1.0, 1), Some(SymbolSelection::Graphic(0)));
    // Inside the upper-left arm of the L.
    assert_eq!(hit_test(&s, 1.0, 3.0, 1), Some(SymbolSelection::Graphic(0)));
    // Inside the notch's bounding box but outside the actual L-shape
    // (a convex point-in-polygon test would wrongly hit this).
    assert_eq!(hit_test(&s, 3.0, 3.0, 1), None);
}

#[test]
fn graphic_handle_position_returns_polygon_vertex() {
    let s = polygon_symbol(vec![[0.0, 0.0], [2.0, 0.0], [1.0, 2.0]], None);
    assert_eq!(
        graphic_handle_position(&s, 0, GraphicHandle::PolygonVertex(2)),
        Some([1.0, 2.0])
    );
    assert_eq!(
        graphic_handle_position(&s, 0, GraphicHandle::PolygonVertex(9)),
        None,
        "out-of-range vertex index is a safe miss"
    );
}

#[test]
fn graphic_handles_returns_one_per_polygon_vertex() {
    let s = polygon_symbol(vec![[0.0, 0.0], [2.0, 0.0], [1.0, 2.0]], None);
    assert_eq!(
        graphic_handles(&s, 0),
        vec![
            (GraphicHandle::PolygonVertex(0), [0.0, 0.0]),
            (GraphicHandle::PolygonVertex(1), [2.0, 0.0]),
            (GraphicHandle::PolygonVertex(2), [1.0, 2.0]),
        ]
    );
}

/// A `PolygonVertex` handle only hit-tests when its polygon is the
/// currently-selected graphic — otherwise a click near one of its
/// (possibly many, tessellated-arc-side) vertices would grab an
/// invisible handle instead of falling through to `hit_test`'s body
/// selection.
#[test]
fn hit_test_graphic_handle_finds_polygon_vertex_when_selected() {
    let s = polygon_symbol(vec![[0.0, 0.0], [2.0, 0.0], [1.0, 2.0]], None);
    let selected = Some(SymbolSelection::Graphic(0));
    let hit = hit_test_graphic_handle(
        &s,
        2.0,
        0.0,
        1.5,
        PartView::normal(1),
        &selected,
        &SymbolSelectionFilter::default(),
    );
    assert_eq!(hit, Some((0, GraphicHandle::PolygonVertex(1))));
}

/// An unselected polygon's vertices don't hit-test at all — a click
/// on its body must select the shape, not silently grab a vertex
/// handle the user can't even see (the draw path only renders
/// handles for the selected graphic).
#[test]
fn hit_test_graphic_handle_ignores_polygon_vertex_when_not_selected() {
    let s = polygon_symbol(vec![[0.0, 0.0], [2.0, 0.0], [1.0, 2.0]], None);
    let hit = hit_test_graphic_handle(
        &s,
        2.0,
        0.0,
        1.5,
        PartView::normal(1),
        &None,
        &SymbolSelectionFilter::default(),
    );
    assert_eq!(
        hit, None,
        "vertex hit-test misses when the polygon isn't selected"
    );

    // The same click still finds the shape via body hit-test — the
    // scenario the fix restores: unselected polygon click selects the
    // body instead of always grabbing a vertex.
    assert_eq!(hit_test(&s, 2.0, 0.0, 1), Some(SymbolSelection::Graphic(0)));
}

#[test]
fn move_graphic_handle_moves_polygon_vertex() {
    let mut s = polygon_symbol(vec![[0.0, 0.0], [2.0, 0.0], [1.0, 2.0]], None);
    move_graphic_handle(&mut s, 0, GraphicHandle::PolygonVertex(1), 9.0, 9.0);
    match &s.graphics[0].kind {
        SymbolGraphicKind::Polygon { vertices } => {
            assert_eq!(vertices[0], [0.0, 0.0], "untouched vertex stays put");
            assert_eq!(vertices[1], [9.0, 9.0], "dragged vertex moves");
            assert_eq!(vertices[2], [1.0, 2.0], "untouched vertex stays put");
        }
        other => panic!("expected Polygon, got {other:?}"),
    }
}

#[test]
fn move_selected_translates_polygon_by_centroid_delta() {
    // Square, centroid (1,1); move the centroid to (5,5) — every
    // vertex shifts by the same (4,4) delta.
    let mut s = polygon_symbol(vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]], None);
    move_selected(&mut s, Some(SymbolSelection::Graphic(0)), 5.0, 5.0);
    match &s.graphics[0].kind {
        SymbolGraphicKind::Polygon { vertices } => {
            assert_eq!(
                vertices,
                &vec![[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]]
            );
        }
        other => panic!("expected Polygon, got {other:?}"),
    }
}

#[test]
fn rotate_selected_about_geometry_center_rotates_polygon_vertices() {
    // Square [0,0]-[2,2], centroid (1,1), rotated 90° CW about its
    // own center maps each corner to the next corner (CW direction).
    let mut s = polygon_symbol(vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]], None);
    rotate_selected_about_geometry_center(&mut s, Some(SymbolSelection::Graphic(0)), true);
    match &s.graphics[0].kind {
        SymbolGraphicKind::Polygon { vertices } => {
            assert_eq!(
                vertices,
                &vec![[0.0, 2.0], [0.0, 0.0], [2.0, 0.0], [2.0, 2.0]]
            );
        }
        other => panic!("expected Polygon, got {other:?}"),
    }
}

#[test]
fn select_in_box_window_includes_polygon_by_bbox() {
    let mut s = polygon_symbol(vec![[0.0, 0.0], [4.0, 0.0], [2.0, 3.0]], None);
    s.graphics[0].part_number = 1;
    // Box fully containing the triangle's bbox — Window hit; with no
    // pins and only this one graphic, a full-containment box resolves
    // to `All` (matches `select_in_box_all_uses_visible_counts`).
    assert_eq!(
        select_in_box(&s, -1.0, -1.0, 5.0, 4.0, BoxSelectKind::Window, 1),
        Some(SymbolSelection::All)
    );
    // Box too small to contain the whole bbox — Window misses it.
    assert_eq!(
        select_in_box(&s, -1.0, -1.0, 1.0, 1.0, BoxSelectKind::Window, 1),
        None
    );
}

#[test]
fn select_in_box_crossing_touches_polygon_bbox() {
    let mut s = polygon_symbol(vec![[0.0, 0.0], [4.0, 0.0], [2.0, 3.0]], None);
    s.graphics[0].part_number = 1;
    // A small box only overlapping the triangle bbox's corner still
    // counts under Crossing (touch semantics).
    assert_eq!(
        select_in_box(&s, -1.0, -1.0, 1.0, 1.0, BoxSelectKind::Crossing, 1),
        Some(SymbolSelection::All)
    );
}

// --- Arc CCW-wraparound convention ---------------------------------------

fn arc_symbol(start_deg: f64, end_deg: f64) -> Symbol {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Arc {
            center: [0.0, 0.0],
            radius: 5.0,
            start_deg,
            end_deg,
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    s
}

/// Rotating a 0°-crossing arc must keep hit-test and the CPU draw
/// arm's tessellated sweep in agreement — the exact bug class this
/// normalization pass fixes. Starts as `270 -> 90` (a 180° arc
/// spanning the world's left half, CCW from 270° through 0° to 90°);
/// rotating it CW 90° stores `180 -> 0` (`rotation.rs`'s independent
/// `rem_euclid`-based normalization produces a wrapped, `end < start`
/// pair here — the exact form the CPU draw path used to mis-render).
#[test]
fn rotated_wraparound_arc_hit_test_and_draw_sweep_agree() {
    let mut s = arc_symbol(270.0, 90.0);
    rotate_selected(&mut s, Some(SymbolSelection::Graphic(0)), true);

    let (start_deg, end_deg, center, radius) = match &s.graphics[0].kind {
        SymbolGraphicKind::Arc {
            start_deg,
            end_deg,
            center,
            radius,
        } => (*start_deg, *end_deg, *center, *radius),
        other => panic!("expected Arc, got {other:?}"),
    };
    assert_eq!(start_deg, 180.0);
    assert_eq!(end_deg, 0.0, "rotation.rs produces the wrapped form");

    // hit_test.rs's independent Arc arm: the rotated arc now spans
    // the bottom half (world angles [180°, 360°)) — below center hits,
    // above center misses.
    assert_eq!(
        hit_test(&s, center[0], center[1] - radius, 1),
        Some(SymbolSelection::Graphic(0)),
        "point at 270° (below center) must be on the rotated arc"
    );
    assert_eq!(
        hit_test(&s, center[0], center[1] + radius, 1),
        None,
        "point at 90° (above center) must be off the rotated arc"
    );

    // The CPU draw arm's tessellated sweep (via the same helper
    // `renderer_scene_canvas::draw_arc_bucket` now calls) must agree
    // on both of the same two points, independently re-deriving
    // "is this angle within the sweep" rather than reusing hit_test's
    // own formula.
    let sweep = signex_gfx::primitive::arc::ccw_wrapped_sweep_rad(
        (start_deg as f32).to_radians(),
        (end_deg as f32).to_radians(),
    );
    let tau = std::f32::consts::TAU;
    let offset_from_start = |x: f64, y: f64| -> f32 {
        let raw = (y as f32).atan2(x as f32) - (start_deg as f32).to_radians();
        raw.rem_euclid(tau)
    };
    let below_offset = offset_from_start(0.0, -radius);
    let above_offset = offset_from_start(0.0, radius);
    assert!(
        below_offset <= sweep + 1e-3,
        "draw arm's sweep must include the 270° point hit-test hit"
    );
    assert!(
        above_offset > sweep + 1e-3,
        "draw arm's sweep must exclude the 90° point hit-test missed"
    );
}

/// Dragging an arc endpoint handle into the lower half-plane yields a
/// negative `atan2` angle. It must be reduced into `[0, 360)` before it
/// reaches disk: a raw negative endpoint trips `migrate_legacy_arc`
/// (which fires on `end_deg < 0.0`) into swapping the pair to its
/// complement on reload, silently turning the 285° arc the user dragged
/// into a 75° arc — the same round-trip data loss the Properties-panel
/// edit path guards against. Regression for the ArcEnd handle writer.
#[test]
fn arc_endpoint_handle_drag_survives_save_reload() {
    use signex_gfx::primitive::arc::ccw_wrapped_sweep_rad;

    let mut s = arc_symbol(30.0, 90.0);
    // Drag the end handle below-and-right of the centre → raw atan2 = -45°.
    move_graphic_handle(&mut s, 0, GraphicHandle::ArcEnd, 1.0, -1.0);

    let (start_deg, end_deg) = match &s.graphics[0].kind {
        SymbolGraphicKind::Arc {
            start_deg, end_deg, ..
        } => (*start_deg, *end_deg),
        other => panic!("expected Arc, got {other:?}"),
    };
    assert!(
        (0.0..360.0).contains(&end_deg),
        "handle-drag endpoint must be reduced into [0, 360), got {end_deg}"
    );
    let in_session = ccw_wrapped_sweep_rad(
        (start_deg as f32).to_radians(),
        (end_deg as f32).to_radians(),
    );

    // Round-trip through the on-disk format: to_toml_string → from_toml_str
    // runs migrate_legacy_arc, which must leave this pair untouched.
    let file = signex_library::SymbolFile::from_symbol(s.clone());
    let toml = file.to_toml_string().expect("serialise");
    let reloaded = signex_library::SymbolFile::from_toml_str(&toml).expect("parse");
    let (rs, re) = match &reloaded.symbols[0].graphics[0].kind {
        SymbolGraphicKind::Arc {
            start_deg, end_deg, ..
        } => (*start_deg, *end_deg),
        other => panic!("expected Arc after reload, got {other:?}"),
    };
    let after = ccw_wrapped_sweep_rad((rs as f32).to_radians(), (re as f32).to_radians());
    assert!(
        (in_session - after).abs() < 1e-4,
        "sweep must survive save/reload: {in_session} rad in-session vs {after} rad reloaded"
    );
}

fn sym_with_graphic(kind: SymbolGraphicKind, fill: Option<[u8; 4]>) -> Symbol {
    let mut s = Symbol::empty("test");
    s.graphics.push(signex_library::SymbolGraphic {
        body_style: 1,
        kind,
        stroke_width: 0.15,
        part_number: 0,
        fill,
        unfilled: false,
    });
    s
}

#[test]
fn text_hit_box_follows_drawn_extent_right_and_down() {
    // 11 glyphs at size 1.27 draw right of the anchor and below it
    // (world y decreasing): x in [0, ~8.4], y in [-1.27, 0].
    let s = sym_with_graphic(
        SymbolGraphicKind::Text {
            position: [0.0, 0.0],
            content: "VCC_IO_BANK".into(),
            size: 1.27,
            font_family: None,
        },
        None,
    );
    let hit = Some(SymbolSelection::Graphic(0));
    assert_eq!(hit_test(&s, 3.0, -0.8, 1), hit);
    assert_eq!(hit_test(&s, 8.0, -1.2, 1), hit);
    // Up-left of the anchor, beyond the grab tolerance: outside the text.
    assert_eq!(hit_test(&s, -1.0, 1.0, 1), None);
    assert_eq!(hit_test(&s, 0.3, 1.0, 1), None);
    // Past the right edge and below the bottom edge (beyond tolerance).
    assert_eq!(hit_test(&s, 10.0, -0.5, 1), None);
    assert_eq!(hit_test(&s, 3.0, -2.0, 1), None);
}

#[test]
fn empty_text_is_grabbable_within_tolerance() {
    let s = sym_with_graphic(
        SymbolGraphicKind::Text {
            position: [0.0, 0.0],
            content: String::new(),
            size: 1.27,
            font_family: None,
        },
        None,
    );
    assert_eq!(hit_test(&s, 0.2, 0.2, 1), Some(SymbolSelection::Graphic(0)));
}

#[test]
fn text_marquee_follows_drawn_extent_right_and_down() {
    // Same word as the click test: draws over x in [0, ~8.4], y in [-1.27, 0].
    let s = sym_with_graphic(
        SymbolGraphicKind::Text {
            position: [0.0, 0.0],
            content: "VCC_IO_BANK".into(),
            size: 1.27,
            font_family: None,
        },
        None,
    );
    // Window around the word selects it; one covering only the anchor end
    // does not.
    assert!(select_in_box(&s, -1.0, 1.0, 9.0, -2.0, BoxSelectKind::Window, 1).is_some());
    assert!(select_in_box(&s, -1.0, 1.0, 2.0, -2.0, BoxSelectKind::Window, 1).is_none());
    // Crossing over the empty area up-left of the anchor does not.
    assert!(select_in_box(&s, -3.0, 3.0, -0.5, 0.5, BoxSelectKind::Crossing, 1).is_none());
    // Crossing over the word's far end does.
    assert!(select_in_box(&s, 7.0, -0.5, 12.0, -2.0, BoxSelectKind::Crossing, 1).is_some());
}

#[test]
fn filled_circle_accepts_interior_click() {
    let kind = SymbolGraphicKind::Circle {
        center: [0.0, 0.0],
        radius: 5.0,
    };
    let filled = sym_with_graphic(kind.clone(), Some([255, 0, 0, 255]));
    let hollow = sym_with_graphic(kind, None);
    assert_eq!(
        hit_test(&filled, 0.0, 0.0, 1),
        Some(SymbolSelection::Graphic(0))
    );
    assert_eq!(hit_test(&hollow, 0.0, 0.0, 1), None);
}
