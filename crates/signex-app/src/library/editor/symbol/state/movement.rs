//! Move + box-select operations for the symbol editor.

use super::rotation::{pin_body_delta, translate_graphic_to};
use super::*;

/// Move the currently-selected element to a new canvas position.
/// Coordinates are in mm; callers should snap to the grid first.
/// For graphics this translates the entire shape so its anchor (TL
/// corner / `from` endpoint / `center` / `position`) lands on `(x, y)`.
pub fn move_selected(sym: &mut Symbol, sel: Option<SymbolSelection>, x: f64, y: f64) {
    match sel {
        Some(SymbolSelection::Pin(idx)) => {
            if let Some(pin) = sym.pins.get_mut(idx) {
                pin.position = [x, y];
            }
        }
        Some(SymbolSelection::Graphic(idx)) => {
            translate_graphic_to(sym, idx, x, y);
        }
        Some(SymbolSelection::Field(key)) => move_field_to(sym, key, x, y),
        // All / Multiple — delta-based movement handled by move_all / move_multiple.
        Some(SymbolSelection::All) | Some(SymbolSelection::Multiple { .. }) | None => {}
    }
}

/// Shift every pin and graphic visible on `view` by `(dx, dy)` mm.
///
/// Used when the user drags with `SymbolSelection::All` active (Ctrl+A
/// select-all, or a box over everything on the unit). `All` names the
/// ACTIVE unit's items, like box-select, delete and rotate do, so other
/// units' items stay put. Field positions follow the policy documented
/// on [`move_multiple`]. The caller computes the delta and snaps it.
pub fn move_all(sym: &mut Symbol, view: PartView, dx: f64, dy: f64) {
    if let Some((pins, graphics)) = selected_items(sym, &Some(SymbolSelection::All), view) {
        move_multiple(sym, &pins, &graphics, dx, dy);
    }
}

/// Whether `indices` names every one of `len` items. Checks the count
/// first so the common partial selection costs nothing.
fn covers_every_index(len: usize, indices: &[usize]) -> bool {
    if indices.len() < len {
        return false;
    }
    let mut seen = vec![false; len];
    for &i in indices {
        if let Some(slot) = seen.get_mut(i) {
            *slot = true;
        }
    }
    seen.into_iter().all(|hit| hit)
}

/// Shift only the specified pins and graphics by `(dx, dy)` mm.
///
/// Used when the user drags with `SymbolSelection::Multiple` active
/// (box selection result). Out-of-range indices are silently skipped.
///
/// Field policy: `designator_pos` / `comment_pos` are stored once per
/// symbol and shared by every unit (units are not first-class yet,
/// #289, and the format has no per-unit positions). Stored positions
/// therefore shift only when the move covers the WHOLE symbol: every
/// pin and graphic of every unit. Moving one unit's whole body on a
/// multi-unit symbol leaves them where they are, otherwise the other
/// units' fields would drift away from bodies that did not move.
/// Default-placed fields follow the active unit's body on their own.
///
/// A symbol with no pins and no graphics has no body to move: the
/// "covers every element" test would hold vacuously, so it is guarded
/// out. Select-all on such a symbol names nothing, and a drag with it
/// must not shift the stored fields; a field is moved by selecting it
/// (`SymbolSelection::Field`), which has its own path.
pub fn move_multiple(
    sym: &mut Symbol,
    pin_indices: &[usize],
    graphic_indices: &[usize],
    dx: f64,
    dy: f64,
) {
    let has_body = !sym.pins.is_empty() || !sym.graphics.is_empty();
    let covers_symbol = has_body
        && covers_every_index(sym.pins.len(), pin_indices)
        && covers_every_index(sym.graphics.len(), graphic_indices);
    for &i in pin_indices {
        if let Some(pin) = sym.pins.get_mut(i) {
            pin.position[0] += dx;
            pin.position[1] += dy;
        }
    }
    for &i in graphic_indices {
        if let Some(g) = sym.graphics.get_mut(i) {
            translate_graphic_by(&mut g.kind, dx, dy);
        }
    }
    if covers_symbol {
        shift_placed_fields(sym, dx, dy);
    }
}

/// Snap every pin/graphic named by `sel` onto the nearest multiple of
/// `step_mm`, in place. Mirrors the footprint editor's
/// `ActiveBarAlignSelectionToGrid` (#426): each element's own anchor
/// point(s) land on the grid independently — a `Rectangle`/`Line`
/// snaps `from` and `to` separately (so a shape already square with
/// the grid on one corner doesn't get skewed to keep it), `Circle`/
/// `Arc` snap `center` only (radius untouched), `Text` snaps
/// `position`, and `Polygon` snaps every vertex. Returns `true` only
/// when a snap actually moved a coordinate — a delta check against the
/// pre-snap value, not merely "the selection resolved to an existing
/// pin/graphic" (#477: a pin or shape already sitting exactly on the
/// grid, or an `All`/`Multiple` selection made entirely of such
/// elements, must report `changed = false` so the caller's undo/redo
/// gate treats it as the no-op it is). See [`super::selected_is_alignable`]
/// for the selection-kind precheck most callers should run first.
pub fn align_selected_to_grid(
    sym: &mut Symbol,
    sel: &Option<SymbolSelection>,
    view: PartView,
    step_mm: f64,
) -> bool {
    let step = step_mm.max(1e-6);
    // `All` names the active unit's items only, as everywhere else.
    let Some((pins, graphics)) = selected_items(sym, sel, view) else {
        return false;
    };
    let mut changed = false;
    for &i in &pins {
        if let Some(pin) = sym.pins.get_mut(i) {
            let before = pin.position;
            snap_pin_to_grid(pin, step);
            changed |= pin.position != before;
        }
    }
    for &i in &graphics {
        if let Some(g) = sym.graphics.get_mut(i) {
            let before = g.kind.clone();
            snap_graphic_to_grid(&mut g.kind, step);
            changed |= g.kind != before;
        }
    }
    changed
}

fn snap_pin_to_grid(pin: &mut SymbolPin, step: f64) {
    pin.position[0] = snap_value_to_grid(pin.position[0], step);
    pin.position[1] = snap_value_to_grid(pin.position[1], step);
}

fn snap_graphic_to_grid(kind: &mut SymbolGraphicKind, step: f64) {
    match kind {
        SymbolGraphicKind::Rectangle { from, to }
        | SymbolGraphicKind::RoundRectangle { from, to, .. }
        | SymbolGraphicKind::Line { from, to } => {
            from[0] = snap_value_to_grid(from[0], step);
            from[1] = snap_value_to_grid(from[1], step);
            to[0] = snap_value_to_grid(to[0], step);
            to[1] = snap_value_to_grid(to[1], step);
        }
        SymbolGraphicKind::Circle { center, .. }
        | SymbolGraphicKind::Arc { center, .. }
        | SymbolGraphicKind::EllipticalArc { center, .. }
        | SymbolGraphicKind::Pie { center, .. } => {
            center[0] = snap_value_to_grid(center[0], step);
            center[1] = snap_value_to_grid(center[1], step);
        }
        SymbolGraphicKind::Bezier { points } => {
            for p in points.iter_mut() {
                p[0] = snap_value_to_grid(p[0], step);
                p[1] = snap_value_to_grid(p[1], step);
            }
        }
        SymbolGraphicKind::Text { position, .. } => {
            position[0] = snap_value_to_grid(position[0], step);
            position[1] = snap_value_to_grid(position[1], step);
        }
        SymbolGraphicKind::Polygon { vertices } => {
            for v in vertices.iter_mut() {
                v[0] = snap_value_to_grid(v[0], step);
                v[1] = snap_value_to_grid(v[1], step);
            }
        }
        SymbolGraphicKind::Image(image) => {
            image.position.x = snap_value_to_grid(image.position.x, step);
            image.position.y = snap_value_to_grid(image.position.y, step);
        }
    }
    // Snapping both corners can shrink a round rectangle's short side.
    kind.clamp_corner_radius();
}

fn snap_value_to_grid(v: f64, step: f64) -> f64 {
    (v / step).round() * step
}

/// Perform a rubber-band box selection against all symbol primitives.
///
/// The selection kind (`Window` / `Crossing`) is determined by the
/// caller from the drag direction before calling this function.
/// Returns `None` when nothing falls inside the box.
#[expect(
    clippy::too_many_arguments,
    reason = "box corners, selection kind, active part and filter are all independent inputs; bundling them would only move the argument list into a one-use struct"
)]
pub fn select_in_box(
    sym: &Symbol,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    kind: BoxSelectKind,
    view: PartView,
    filter: &SymbolSelectionFilter,
) -> Option<SymbolSelection> {
    let xmin = x0.min(x1);
    let xmax = x0.max(x1);
    let ymin = y0.min(y1);
    let ymax = y0.max(y1);

    let mut pin_indices = Vec::new();
    for (i, pin) in sym.pins.iter().enumerate() {
        if !filter.pins || !super::pin_on_part(pin, view) {
            continue;
        }
        let hit = match kind {
            BoxSelectKind::Window => {
                point_in_box(pin.position[0], pin.position[1], xmin, xmax, ymin, ymax)
            }
            BoxSelectKind::Crossing => {
                let (bdx, bdy) = pin_body_delta(pin);
                let bx = pin.position[0] + bdx;
                let by = pin.position[1] + bdy;
                point_in_box(pin.position[0], pin.position[1], xmin, xmax, ymin, ymax)
                    || point_in_box(bx, by, xmin, xmax, ymin, ymax)
                    || segment_crosses_box(
                        [pin.position[0], pin.position[1]],
                        [bx, by],
                        xmin,
                        xmax,
                        ymin,
                        ymax,
                    )
            }
        };
        if hit {
            pin_indices.push(i);
        }
    }

    let mut graphic_indices = Vec::new();
    for (i, g) in sym.graphics.iter().enumerate() {
        if !super::graphic_on_part(g, view) || !filter.allows_graphic(&g.kind) {
            continue;
        }
        let hit = match kind {
            BoxSelectKind::Window => graphic_fully_inside_box(&g.kind, xmin, xmax, ymin, ymax),
            BoxSelectKind::Crossing => graphic_intersects_box(&g.kind, xmin, xmax, ymin, ymax),
        };
        if hit {
            graphic_indices.push(i);
        }
    }

    if pin_indices.is_empty() && graphic_indices.is_empty() {
        return None;
    }
    // Compare against the counts of items VISIBLE on the active unit,
    // not the whole-symbol totals — otherwise a box enclosing every
    // visible item never resolves to `All` on a multi-unit symbol,
    // silently downgrading to `Multiple` (whose Delete is not the
    // documented accidental-wipe no-op).
    let visible_pins = sym
        .pins
        .iter()
        .filter(|p| super::pin_on_part(p, view))
        .count();
    let visible_graphics = sym
        .graphics
        .iter()
        .filter(|g| super::graphic_on_part(g, view))
        .count();
    // `All` means "every item", so a box taken under a restricted
    // filter must stay `Multiple` - `All` would move/delete the
    // filtered-out kinds too.
    if filter.is_unrestricted()
        && pin_indices.len() == visible_pins
        && graphic_indices.len() == visible_graphics
    {
        return Some(SymbolSelection::All);
    }
    Some(SymbolSelection::Multiple {
        pin_indices,
        graphic_indices,
    })
}

fn point_in_box(x: f64, y: f64, xmin: f64, xmax: f64, ymin: f64, ymax: f64) -> bool {
    x >= xmin && x <= xmax && y >= ymin && y <= ymax
}

fn graphic_fully_inside_box(
    kind: &SymbolGraphicKind,
    xmin: f64,
    xmax: f64,
    ymin: f64,
    ymax: f64,
) -> bool {
    match kind {
        SymbolGraphicKind::Rectangle { from, to } | SymbolGraphicKind::Line { from, to } => {
            let (gx0, gx1) = (from[0].min(to[0]), from[0].max(to[0]));
            let (gy0, gy1) = (from[1].min(to[1]), from[1].max(to[1]));
            gx0 >= xmin && gx1 <= xmax && gy0 >= ymin && gy1 <= ymax
        }
        SymbolGraphicKind::Circle { center, radius }
        | SymbolGraphicKind::Arc { center, radius, .. } => {
            center[0] - radius >= xmin
                && center[0] + radius <= xmax
                && center[1] - radius >= ymin
                && center[1] + radius <= ymax
        }
        SymbolGraphicKind::Text {
            position,
            content,
            size,
            ..
        } => {
            let (gx0, gx1, gy0, gy1) = super::hit_test::text_bounds(position, content, *size, 0.0);
            gx0 >= xmin && gx1 <= xmax && gy0 >= ymin && gy1 <= ymax
        }
        SymbolGraphicKind::Polygon { vertices } => match polygon_bbox(vertices) {
            Some((gx0, gy0, gx1, gy1)) => gx0 >= xmin && gx1 <= xmax && gy0 >= ymin && gy1 <= ymax,
            None => false,
        },
        SymbolGraphicKind::Image(image) => {
            let (lo, hi) = image.bounds();
            lo.x >= xmin && hi.x <= xmax && lo.y >= ymin && hi.y <= ymax
        }
        SymbolGraphicKind::Bezier { .. }
        | SymbolGraphicKind::Pie { .. }
        | SymbolGraphicKind::EllipticalArc { .. }
        | SymbolGraphicKind::RoundRectangle { .. } => {
            match polygon_bbox(&kind.flattened_outline()) {
                Some((gx0, gy0, gx1, gy1)) => {
                    gx0 >= xmin && gx1 <= xmax && gy0 >= ymin && gy1 <= ymax
                }
                None => false,
            }
        }
    }
}

fn graphic_intersects_box(
    kind: &SymbolGraphicKind,
    xmin: f64,
    xmax: f64,
    ymin: f64,
    ymax: f64,
) -> bool {
    match kind {
        SymbolGraphicKind::Rectangle { from, to } | SymbolGraphicKind::Line { from, to } => {
            let (gx0, gx1) = (from[0].min(to[0]), from[0].max(to[0]));
            let (gy0, gy1) = (from[1].min(to[1]), from[1].max(to[1]));
            gx0 <= xmax && gx1 >= xmin && gy0 <= ymax && gy1 >= ymin
        }
        SymbolGraphicKind::Circle { center, radius }
        | SymbolGraphicKind::Arc { center, radius, .. } => {
            let (cx, cy, r) = (center[0], center[1], *radius);
            cx - r <= xmax && cx + r >= xmin && cy - r <= ymax && cy + r >= ymin
        }
        SymbolGraphicKind::Text {
            position,
            content,
            size,
            ..
        } => {
            let (gx0, gx1, gy0, gy1) = super::hit_test::text_bounds(position, content, *size, 0.0);
            gx0 <= xmax && gx1 >= xmin && gy0 <= ymax && gy1 >= ymin
        }
        SymbolGraphicKind::Polygon { vertices } => match polygon_bbox(vertices) {
            Some((gx0, gy0, gx1, gy1)) => gx0 <= xmax && gx1 >= xmin && gy0 <= ymax && gy1 >= ymin,
            None => false,
        },
        SymbolGraphicKind::Image(image) => {
            let (lo, hi) = image.bounds();
            lo.x <= xmax && hi.x >= xmin && lo.y <= ymax && hi.y >= ymin
        }
        SymbolGraphicKind::Bezier { .. }
        | SymbolGraphicKind::Pie { .. }
        | SymbolGraphicKind::EllipticalArc { .. }
        | SymbolGraphicKind::RoundRectangle { .. } => {
            match polygon_bbox(&kind.flattened_outline()) {
                Some((gx0, gy0, gx1, gy1)) => {
                    gx0 <= xmax && gx1 >= xmin && gy0 <= ymax && gy1 >= ymin
                }
                None => false,
            }
        }
    }
}

/// Axis-aligned bounding box over a polygon's vertices. `None` for an
/// empty vertex list (degenerate — box-select treats it as a miss).
fn polygon_bbox(vertices: &[[f64; 2]]) -> Option<(f64, f64, f64, f64)> {
    let mut bounds: Option<(f64, f64, f64, f64)> = None;
    for v in vertices {
        bounds = Some(match bounds {
            Some((x0, y0, x1, y1)) => (x0.min(v[0]), y0.min(v[1]), x1.max(v[0]), y1.max(v[1])),
            None => (v[0], v[1], v[0], v[1]),
        });
    }
    bounds
}

fn segment_crosses_box(
    a: [f64; 2],
    b: [f64; 2],
    xmin: f64,
    xmax: f64,
    ymin: f64,
    ymax: f64,
) -> bool {
    if point_in_box(a[0], a[1], xmin, xmax, ymin, ymax)
        || point_in_box(b[0], b[1], xmin, xmax, ymin, ymax)
    {
        return true;
    }
    let box_edges: [([f64; 2], [f64; 2]); 4] = [
        ([xmin, ymin], [xmax, ymin]),
        ([xmax, ymin], [xmax, ymax]),
        ([xmax, ymax], [xmin, ymax]),
        ([xmin, ymax], [xmin, ymin]),
    ];
    box_edges
        .iter()
        .any(|(p, q)| segments_intersect(a, b, *p, *q))
}

fn segments_intersect(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let cross2d = |o: [f64; 2], p: [f64; 2], q: [f64; 2]| -> f64 {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let d1 = cross2d(c, d, a);
    let d2 = cross2d(c, d, b);
    let d3 = cross2d(a, b, c);
    let d4 = cross2d(a, b, d);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_library::{SymbolGraphic, SymbolGraphicKind, SymbolPin};

    /// Two units, each a pin plus a rectangle, sharing one stored
    /// designator and one stored value.
    fn two_unit_symbol() -> Symbol {
        let mut s = Symbol::empty("T");
        for (part, x) in [(1u8, 0.0), (2u8, 40.0)] {
            let mut p = SymbolPin::new("1", "P");
            p.position = [x, 0.0];
            p.part_number = part;
            s.pins.push(p);
            s.graphics.push(SymbolGraphic {
                body_style: 1,
                kind: SymbolGraphicKind::Rectangle {
                    from: [x, -5.08],
                    to: [x + 10.16, 5.08],
                },
                stroke_width: 0.15,
                part_number: part,
                fill: None,
                unfilled: false,
            });
        }
        s.designator_pos = Some([0.0, 7.62]);
        s.comment_pos = Some([0.0, -7.62]);
        s
    }

    #[test]
    fn selection_spanning_every_unit_moves_the_stored_fields() {
        let mut s = two_unit_symbol();

        move_multiple(&mut s, &[0, 1], &[0, 1], 2.54, 1.27);

        assert_eq!(s.pins[0].position, [2.54, 1.27]);
        assert_eq!(s.pins[1].position, [42.54, 1.27], "unit B moved too");
        assert_eq!(s.designator_pos, Some([2.54, 8.89]));
        assert_eq!(s.comment_pos, Some([2.54, -6.35]));
    }

    #[test]
    fn selection_missing_one_graphic_of_another_unit_leaves_fields_alone() {
        let mut s = two_unit_symbol();

        move_multiple(&mut s, &[0, 1], &[0], 2.54, 0.0);

        assert_eq!(s.designator_pos, Some([0.0, 7.62]));
        assert_eq!(s.comment_pos, Some([0.0, -7.62]));
    }

    #[test]
    fn one_unit_move_leaves_the_stored_fields_alone() {
        let mut s = two_unit_symbol();

        move_all(&mut s, PartView::normal(1), 2.54, 0.0);

        assert_eq!(s.pins[0].position, [2.54, 0.0]);
        assert_eq!(s.pins[1].position, [40.0, 0.0]);
        assert_eq!(s.designator_pos, Some([0.0, 7.62]));
    }

    #[test]
    fn align_with_select_all_snaps_only_the_active_unit() {
        let mut s = two_unit_symbol();
        s.pins[0].position = [0.3, 0.0];
        s.pins[1].position = [40.3, 0.0];

        let changed = align_selected_to_grid(
            &mut s,
            &Some(SymbolSelection::All),
            PartView::normal(2),
            1.27,
        );

        assert!(changed);
        assert_eq!(s.pins[0].position, [0.3, 0.0], "hidden unit 1 untouched");
        assert_ne!(s.pins[1].position, [40.3, 0.0], "active unit 2 snapped");
    }

    #[test]
    fn covers_every_index_needs_each_one_named() {
        assert!(covers_every_index(3, &[2, 0, 1]));
        assert!(!covers_every_index(3, &[0, 0, 1]), "right count, a gap");
        assert!(!covers_every_index(3, &[0, 1]));
        assert!(covers_every_index(0, &[]));
    }

    #[test]
    fn a_symbol_with_no_pins_or_graphics_does_not_shift_its_stored_fields() {
        let mut s = Symbol::empty("T");
        s.designator_pos = Some([0.0, 7.62]);
        s.comment_pos = Some([0.0, -7.62]);

        move_all(&mut s, PartView::normal(1), 2.54, 2.54);
        move_multiple(&mut s, &[], &[], 2.54, 2.54);

        assert_eq!(s.designator_pos, Some([0.0, 7.62]));
        assert_eq!(s.comment_pos, Some([0.0, -7.62]));
    }
}
