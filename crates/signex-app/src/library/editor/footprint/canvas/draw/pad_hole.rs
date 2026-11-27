//! The drilled hole of a pad on the footprint canvas: a round drill, or a
//! slot drawn as an obround as long as the slot and as wide as the drill,
//! turned by the hole rotation inside the pad's own frame (#2895). The
//! slot is the shape the Properties illustration draws (mockup row 125).

use iced::widget::canvas::{self, Path, Stroke};
use iced::{Color, Point};

use super::super::super::state::EditorPad;

/// Segments of each half circle of the outline.
const HALF_CIRCLE_SEGMENTS: usize = 12;

/// The hole outline of `pad` in pad-local screen pixels (`scale` px per
/// mm, centred on the origin, before the pad's rotation), or `None` for a
/// pad without a drill. A slot shorter than its drill is drawn round, as
/// the illustration draws it.
pub(super) fn hole_outline_px(pad: &EditorPad, scale: f32) -> Option<Vec<Point>> {
    let drill = pad.drill_diameter_mm.filter(|d| *d > 1e-6)?;
    let length = pad
        .passthrough
        .drill_slot_length_mm
        .unwrap_or(drill)
        .max(drill);
    let radius = (drill * 0.5) as f32 * scale;
    let reach = ((length - drill) * 0.5) as f32 * scale;
    let turn = (pad.hole_rotation_deg.unwrap_or(0.0) as f32).to_radians();
    let (sin, cos) = turn.sin_cos();
    let half_circle = |centre_x: f32, from: f32| {
        (0..=HALF_CIRCLE_SEGMENTS).map(move |i| {
            let t = from + i as f32 / HALF_CIRCLE_SEGMENTS as f32 * std::f32::consts::PI;
            (centre_x + radius * t.cos(), radius * t.sin())
        })
    };
    let quarter = std::f32::consts::FRAC_PI_2;
    let points = half_circle(reach, -quarter)
        .chain(half_circle(-reach, quarter))
        .map(|(x, y)| Point::new(x * cos - y * sin, x * sin + y * cos))
        .collect();
    Some(points)
}

/// Draw `pad`'s hole as a black opening over its copper, into a frame
/// already placed at the pad's centre and rotation.
pub(super) fn draw_pad_hole(
    frame: &mut canvas::Frame,
    pad: &EditorPad,
    scale: f32,
    is_selected: bool,
) {
    let Some(points) = hole_outline_px(pad, scale) else {
        return;
    };
    let hole_path = Path::new(|b| {
        let mut points = points.iter();
        if let Some(first) = points.next() {
            b.move_to(*first);
        }
        for p in points {
            b.line_to(*p);
        }
        b.close();
    });
    frame.fill(&hole_path, Color::BLACK);
    frame.stroke(
        &hole_path,
        Stroke::default()
            .with_width(0.8)
            .with_color(if is_selected {
                Color::WHITE
            } else {
                Color::from_rgba(0.0, 0.0, 0.0, 0.85)
            }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALE: f32 = 10.0;

    fn pad(drill: Option<f64>, slot: Option<f64>, hole_rotation: Option<f64>) -> EditorPad {
        let mut pad = EditorPad::new_default("1".into(), (0.0, 0.0));
        pad.drill_diameter_mm = drill;
        pad.passthrough.drill_slot_length_mm = slot;
        pad.hole_rotation_deg = hole_rotation;
        pad
    }

    /// `(min_x, min_y, max_x, max_y)` of `points`.
    fn extents(points: &[Point]) -> (f32, f32, f32, f32) {
        points.iter().fold(
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
            |(x0, y0, x1, y1), p| (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)),
        )
    }

    fn assert_extents(points: &[Point], half_x: f32, half_y: f32) {
        let (x0, y0, x1, y1) = extents(points);
        for (got, want) in [(x0, -half_x), (y0, -half_y), (x1, half_x), (y1, half_y)] {
            assert!((got - want).abs() < 1e-3, "extents {:?}", (x0, y0, x1, y1));
        }
    }

    #[test]
    fn a_pad_without_a_drill_has_no_hole() {
        assert!(hole_outline_px(&pad(None, None, None), SCALE).is_none());
        assert!(hole_outline_px(&pad(Some(0.0), Some(2.0), None), SCALE).is_none());
    }

    #[test]
    fn a_round_drill_is_a_circle_of_the_drill_diameter() {
        let points = hole_outline_px(&pad(Some(0.8), None, Some(30.0)), SCALE).unwrap();
        for p in &points {
            let r = (p.x * p.x + p.y * p.y).sqrt();
            assert!(
                (r - 4.0).abs() < 1e-3,
                "point {p:?} is {r} px from the centre"
            );
        }
    }

    #[test]
    fn a_slot_is_as_long_as_the_slot_and_as_wide_as_the_drill() {
        // 0.8 mm drill, 2.0 mm slot: 20 px by 8 px at 10 px/mm.
        let points = hole_outline_px(&pad(Some(0.8), Some(2.0), None), SCALE).unwrap();
        assert_extents(&points, 10.0, 4.0);
        // The straight sides are the drill width apart, not a stretched circle.
        let on_side = points.iter().filter(|p| (p.y.abs() - 4.0).abs() < 1e-3);
        assert!(on_side.filter(|p| p.x.abs() > 5.0).count() >= 4);
    }

    #[test]
    fn a_slot_turns_by_its_hole_rotation() {
        let points = hole_outline_px(&pad(Some(0.8), Some(2.0), Some(90.0)), SCALE).unwrap();
        assert_extents(&points, 4.0, 10.0);
    }

    #[test]
    fn a_slot_shorter_than_its_drill_is_drawn_round() {
        let points = hole_outline_px(&pad(Some(1.0), Some(0.5), None), SCALE).unwrap();
        assert_extents(&points, 5.0, 5.0);
    }
}
