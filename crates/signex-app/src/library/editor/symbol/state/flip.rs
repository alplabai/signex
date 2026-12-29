//! Flip Selection and Move Selection By (#2602): the selection mirrored
//! left-right about the centre of its extent, or shifted by a typed offset.

use super::rotation::pin_body_delta;
use super::*;

/// The pin and graphic indices `sel` names; `All` names what `view` shows,
/// as box-select and Move do. `None` for no selection and for a field.
pub fn selected_items(
    sym: &Symbol,
    sel: &Option<SymbolSelection>,
    view: PartView,
) -> Option<(Vec<usize>, Vec<usize>)> {
    Some(match sel.as_ref()? {
        SymbolSelection::Pin(i) => (vec![*i], Vec::new()),
        SymbolSelection::Graphic(i) => (Vec::new(), vec![*i]),
        SymbolSelection::Multiple {
            pin_indices,
            graphic_indices,
        } => (pin_indices.clone(), graphic_indices.clone()),
        SymbolSelection::All => (
            (0..sym.pins.len())
                .filter(|&i| pin_on_part(&sym.pins[i], view))
                .collect(),
            (0..sym.graphics.len())
                .filter(|&i| graphic_on_part(&sym.graphics[i], view))
                .collect(),
        ),
        SymbolSelection::Field(_) => return None,
    })
}

/// Shift the selection by `(dx, dy)` mm. A field selection and no selection
/// move nothing.
pub fn move_selected_by(
    sym: &mut Symbol,
    sel: &Option<SymbolSelection>,
    view: PartView,
    dx: f64,
    dy: f64,
) {
    if let Some((pins, graphics)) = selected_items(sym, sel, view) {
        move_multiple(sym, &pins, &graphics, dx, dy);
    }
}

/// Mirror the selection left-right about the vertical line through the
/// middle of its extent. A pin points the other way; a text keeps its
/// reading direction and only its anchor moves.
pub fn flip_selected_horizontal(sym: &mut Symbol, sel: &Option<SymbolSelection>, view: PartView) {
    let Some((pins, graphics)) = selected_items(sym, sel, view) else {
        return;
    };
    let Some(axis) = extent_centre_x(sym, &pins, &graphics) else {
        return;
    };
    for &i in &pins {
        if let Some(pin) = sym.pins.get_mut(i) {
            pin.position[0] = mirror_x(pin.position[0], axis);
            pin.orientation = mirrored_orientation(pin.orientation);
        }
    }
    for &i in &graphics {
        if let Some(g) = sym.graphics.get_mut(i) {
            flip_graphic(&mut g.kind, axis);
        }
    }
}

fn mirror_x(x: f64, axis: f64) -> f64 {
    2.0 * axis - x
}

fn mirror_point(p: &mut [f64; 2], axis: f64) {
    p[0] = mirror_x(p[0], axis);
}

/// A counter-clockwise sweep from `start` to `end` seen in a mirror: it
/// runs from `180 - end` to `180 - start`, counter-clockwise again.
fn mirror_sweep(start_deg: &mut f64, end_deg: &mut f64) {
    let (start, end) = (*start_deg, *end_deg);
    *start_deg = (180.0 - end).rem_euclid(360.0);
    *end_deg = (180.0 - start).rem_euclid(360.0);
}

fn mirrored_orientation(o: PinOrientation) -> PinOrientation {
    match o {
        PinOrientation::Left => PinOrientation::Right,
        PinOrientation::Right => PinOrientation::Left,
        other => other,
    }
}

/// Mirror one graphic about `x = axis`. A rectangle keeps `from` on its
/// left side.
fn flip_graphic(kind: &mut SymbolGraphicKind, axis: f64) {
    match kind {
        SymbolGraphicKind::Rectangle { from, to }
        | SymbolGraphicKind::RoundRectangle { from, to, .. } => {
            let (left, right) = (from[0], to[0]);
            from[0] = mirror_x(right, axis);
            to[0] = mirror_x(left, axis);
        }
        SymbolGraphicKind::Line { from, to } => {
            mirror_point(from, axis);
            mirror_point(to, axis);
        }
        SymbolGraphicKind::Circle { center, .. } => mirror_point(center, axis),
        SymbolGraphicKind::Arc {
            center,
            start_deg,
            end_deg,
            ..
        }
        | SymbolGraphicKind::Pie {
            center,
            start_deg,
            end_deg,
            ..
        }
        | SymbolGraphicKind::EllipticalArc {
            center,
            start_deg,
            end_deg,
            ..
        } => {
            mirror_point(center, axis);
            mirror_sweep(start_deg, end_deg);
        }
        SymbolGraphicKind::Text { position, .. } => mirror_point(position, axis),
        SymbolGraphicKind::Polygon { vertices } => {
            for v in vertices.iter_mut() {
                mirror_point(v, axis);
            }
        }
        SymbolGraphicKind::Bezier { points } => {
            for p in points.iter_mut() {
                mirror_point(p, axis);
            }
        }
        // The box mirrors and the picture stays as drawn, as a sheet image
        // does (#4367).
        SymbolGraphicKind::Image(image) => {
            image.position.x = mirror_x(image.position.x + image.width, axis);
        }
    }
}

/// The x of the middle of what `pins` and `graphics` cover: a pin from its
/// connection point to its body end, a round shape out to its radius.
/// `None` when they name nothing that exists.
fn extent_centre_x(sym: &Symbol, pins: &[usize], graphics: &[usize]) -> Option<f64> {
    let mut xs: Vec<f64> = Vec::new();
    for pin in pins.iter().filter_map(|&i| sym.pins.get(i)) {
        let (dx, _) = pin_body_delta(pin);
        xs.extend([pin.position[0], pin.position[0] + dx]);
    }
    for g in graphics.iter().filter_map(|&i| sym.graphics.get(i)) {
        match &g.kind {
            SymbolGraphicKind::Rectangle { from, to }
            | SymbolGraphicKind::RoundRectangle { from, to, .. }
            | SymbolGraphicKind::Line { from, to } => xs.extend([from[0], to[0]]),
            SymbolGraphicKind::Circle { center, radius }
            | SymbolGraphicKind::Arc { center, radius, .. }
            | SymbolGraphicKind::Pie { center, radius, .. } => {
                xs.extend([center[0] - radius, center[0] + radius]);
            }
            SymbolGraphicKind::EllipticalArc {
                center, radius_x, ..
            } => xs.extend([center[0] - radius_x, center[0] + radius_x]),
            SymbolGraphicKind::Text { position, .. } => xs.push(position[0]),
            SymbolGraphicKind::Polygon { vertices } => xs.extend(vertices.iter().map(|v| v[0])),
            SymbolGraphicKind::Bezier { points } => xs.extend(points.iter().map(|p| p[0])),
            SymbolGraphicKind::Image(image) => {
                xs.extend([image.position.x, image.position.x + image.width]);
            }
        }
    }
    let min = xs.iter().copied().reduce(f64::min)?;
    let max = xs.iter().copied().reduce(f64::max)?;
    Some((min + max) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_library::SymbolGraphic;

    fn graphic(kind: SymbolGraphicKind) -> SymbolGraphic {
        SymbolGraphic {
            body_style: 1,
            kind,
            stroke_width: 0.15,
            fill: None,
            part_number: 0,
            unfilled: false,
        }
    }

    fn pin_and_both_graphics() -> Option<SymbolSelection> {
        Some(SymbolSelection::Multiple {
            pin_indices: vec![0],
            graphic_indices: vec![0, 1],
        })
    }

    /// A rectangle from x 0 to 10, a pin out of its right edge (x 10 to
    /// 12) and an arc inside its left edge: the flip keeps the extent, 0
    /// to 12, and the pin comes out of the left edge.
    #[test]
    fn a_flip_mirrors_about_the_middle_of_the_selection() {
        let mut sym = Symbol::empty("T");
        sym.graphics.push(graphic(SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [10.0, 5.0],
        }));
        sym.graphics.push(graphic(SymbolGraphicKind::Arc {
            center: [2.0, 2.0],
            radius: 1.0,
            start_deg: 0.0,
            end_deg: 90.0,
        }));
        let mut pin = signex_library::SymbolPin::new("1", "A");
        pin.position = [12.0, 2.0];
        pin.orientation = PinOrientation::Left;
        pin.length = 2.0;
        sym.pins.push(pin);

        flip_selected_horizontal(&mut sym, &pin_and_both_graphics(), PartView::normal(1));

        assert_eq!(
            sym.graphics[0].kind,
            SymbolGraphicKind::Rectangle {
                from: [2.0, 0.0],
                to: [12.0, 5.0],
            },
            "the extent runs from 0 to 12, so the axis is x = 6"
        );
        assert_eq!(
            sym.graphics[1].kind,
            SymbolGraphicKind::Arc {
                center: [10.0, 2.0],
                radius: 1.0,
                start_deg: 90.0,
                end_deg: 180.0,
            },
            "the quarter up and right becomes the quarter up and left"
        );
        assert_eq!(sym.pins[0].position, [0.0, 2.0]);
        assert_eq!(sym.pins[0].orientation, PinOrientation::Right);
    }

    /// No selection and a field selection flip and move nothing.
    #[test]
    fn nothing_selected_flips_and_moves_nothing() {
        let mut sym = Symbol::empty("T");
        sym.graphics.push(graphic(SymbolGraphicKind::Line {
            from: [0.0, 0.0],
            to: [4.0, 0.0],
        }));
        let before = sym.clone();
        for sel in [None, Some(SymbolSelection::Field(FieldKey::Value))] {
            flip_selected_horizontal(&mut sym, &sel, PartView::normal(1));
            move_selected_by(&mut sym, &sel, PartView::normal(1), 1.0, 1.0);
            assert_eq!(sym, before);
        }
    }

    #[test]
    fn move_by_shifts_the_selected_graphic() {
        let mut sym = Symbol::empty("T");
        sym.graphics.push(graphic(SymbolGraphicKind::Circle {
            center: [1.0, 1.0],
            radius: 1.0,
        }));
        sym.graphics.push(graphic(SymbolGraphicKind::Circle {
            center: [5.0, 5.0],
            radius: 1.0,
        }));
        let sel = Some(SymbolSelection::Graphic(1));
        move_selected_by(&mut sym, &sel, PartView::normal(1), 2.5, -1.25);
        assert_eq!(
            sym.graphics[1].kind,
            SymbolGraphicKind::Circle {
                center: [7.5, 3.75],
                radius: 1.0,
            }
        );
        assert_eq!(
            sym.graphics[0].kind,
            SymbolGraphicKind::Circle {
                center: [1.0, 1.0],
                radius: 1.0,
            },
            "only the selection moves"
        );
    }
}
