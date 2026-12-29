//! The symbol's world-space bounding box, shared by Fit and the canvas.

use super::hit_test::text_bounds;
use super::rotation::pin_body_delta;
use super::*;

/// Margin around the body rectangle, in mm.
const BODY_MARGIN_MM: f64 = 5.08;
/// Margin around each pin, in mm.
const PIN_MARGIN_MM: f64 = 1.27;

/// Grow `bounds` to hold the rectangle between two corners.
fn include_rect(bounds: &mut Option<(f64, f64, f64, f64)>, x0: f64, y0: f64, x1: f64, y1: f64) {
    let (rx0, ry0, rx1, ry1) = (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
    match bounds {
        Some((min_x, min_y, max_x, max_y)) => {
            *min_x = min_x.min(rx0);
            *min_y = min_y.min(ry0);
            *max_x = max_x.max(rx1);
            *max_y = max_y.max(ry1);
        }
        None => *bounds = Some((rx0, ry0, rx1, ry1)),
    }
}

/// World-space `(min_x, min_y, max_x, max_y)` around the body, every pin
/// (tip and body end) and every graphic. A symbol with nothing in it gets
/// a small box around the origin so Fit keeps the origin marker centred.
pub fn symbol_bbox(sym: &Symbol) -> (f64, f64, f64, f64) {
    let mut bounds = None;

    let body = sym.graphics.iter().find_map(|g| match &g.kind {
        SymbolGraphicKind::Rectangle { from, to } => Some((from, to)),
        _ => None,
    });
    if let Some((from, to)) = body {
        include_rect(
            &mut bounds,
            from[0].min(to[0]) - BODY_MARGIN_MM,
            from[1].min(to[1]) - BODY_MARGIN_MM,
            from[0].max(to[0]) + BODY_MARGIN_MM,
            from[1].max(to[1]) + BODY_MARGIN_MM,
        );
    }

    for pin in &sym.pins {
        let (dx, dy) = pin_body_delta(pin);
        let [x, y] = pin.position;
        include_rect(
            &mut bounds,
            x.min(x + dx) - PIN_MARGIN_MM,
            y.min(y + dy) - PIN_MARGIN_MM,
            x.max(x + dx) + PIN_MARGIN_MM,
            y.max(y + dy) + PIN_MARGIN_MM,
        );
    }

    for g in &sym.graphics {
        match &g.kind {
            SymbolGraphicKind::Rectangle { from, to } | SymbolGraphicKind::Line { from, to } => {
                include_rect(&mut bounds, from[0], from[1], to[0], to[1]);
            }
            SymbolGraphicKind::Circle { center, radius }
            | SymbolGraphicKind::Arc { center, radius, .. } => include_rect(
                &mut bounds,
                center[0] - radius,
                center[1] - radius,
                center[0] + radius,
                center[1] + radius,
            ),
            SymbolGraphicKind::Text {
                position,
                content,
                size,
                ..
            } => {
                let (x0, x1, y0, y1) = text_bounds(position, content, *size, 0.0);
                include_rect(&mut bounds, x0, y0, x1, y1);
            }
            SymbolGraphicKind::Polygon { vertices } => {
                for v in vertices {
                    include_rect(&mut bounds, v[0], v[1], v[0], v[1]);
                }
            }
            SymbolGraphicKind::Image(image) => {
                let (lo, hi) = image.bounds();
                include_rect(&mut bounds, lo.x, lo.y, hi.x, hi.y);
            }
            kind @ (SymbolGraphicKind::Bezier { .. }
            | SymbolGraphicKind::Pie { .. }
            | SymbolGraphicKind::EllipticalArc { .. }
            | SymbolGraphicKind::RoundRectangle { .. }) => {
                for v in kind.flattened_outline() {
                    include_rect(&mut bounds, v[0], v[1], v[0], v[1]);
                }
            }
        }
    }

    bounds.unwrap_or((-1.27, -1.27, 1.27, 1.27))
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_library::SymbolGraphic;

    #[test]
    fn every_pin_orientation_is_inside_the_box() {
        for orientation in [
            PinOrientation::Up,
            PinOrientation::Down,
            PinOrientation::Left,
            PinOrientation::Right,
        ] {
            let mut sym = Symbol::empty("T");
            let mut pin = SymbolPin::new("1", "P");
            pin.position = [50.0, 50.0];
            pin.length = 5.08;
            pin.orientation = orientation;
            let (dx, dy) = pin_body_delta(&pin);
            sym.pins.push(pin);

            let (x0, y0, x1, y1) = symbol_bbox(&sym);

            let inside = |x: f64, y: f64| x0 <= x && x <= x1 && y0 <= y && y <= y1;
            assert!(inside(50.0, 50.0), "{orientation:?} tip");
            assert!(inside(50.0 + dx, 50.0 + dy), "{orientation:?} body end");
        }
    }

    #[test]
    fn a_text_box_extends_right_and_up_from_its_anchor() {
        let mut sym = Symbol::empty("T");
        sym.graphics.push(SymbolGraphic {
            body_style: 1,
            kind: SymbolGraphicKind::Text {
                position: [10.0, 10.0],
                content: "A long label".to_owned(),
                size: 1.27,
                font_family: None,
            },
            stroke_width: 0.15,
            part_number: 1,
            fill: None,
            unfilled: false,
        });
        let (x0, y0, x1, y1) = symbol_bbox(&sym);
        let (bx0, bx1, by0, by1) = text_bounds(&[10.0, 10.0], "A long label", 1.27, 0.0);
        assert!(x0 <= bx0 && bx1 <= x1 && y0 <= by0 && by1 <= y1);
        assert!(x1 > 10.0 + 1.27, "right of the anchor, not +-size");
    }
}
