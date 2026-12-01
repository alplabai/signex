//! How the area illustration shapes the pour's corner and fills it (#3362,
//! mockup row 99): the Corners and Corner Size rows round or chamfer the
//! drawn corner, and Fill Mode draws the fill solid or as a hatch grid. The
//! fill and the outline read the same corner path, so they never disagree.
//! A selection that differs on Corners or Fill Mode is drawn sharp and
//! solid (proposed defaults, docs/DECISIONS.md 2026-12-01).

use iced::{Point, Rectangle};
use signex_types::zone_pour_shape::{
    HATCH_GAP_DEFAULT_MM, HATCH_WIDTH_DEFAULT_MM, PourCorners, PourFillMode,
};
use signex_widgets::property_illustration::{
    FieldId, Ink, Paint, Part, Primitive, Style, Tint, Weight,
};

use super::super::ZoneFacts;

/// View units per mm of the drawn corner and hatch.
const VIEW_PER_MM: f32 = 22.0;
/// The drawn corner size stays between these, view units, so it shows and
/// leaves the pads their room.
const CORNER_VIEW_RANGE: (f32, f32) = (10.0, 36.0);
/// The corner size drawn while the pours' own is 0 or not shared, mm.
const CORNER_STAND_IN_MM: f64 = 1.0;
/// The distance between hatch lines stays between these, view units.
const HATCH_PITCH_RANGE: (f32, f32) = (7.0, 22.0);
/// Segments of a rounded corner's arc.
const ARC_STEPS: usize = 8;

/// The drawn corner of the pour.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Corner {
    Sharp,
    Rounded(f32),
    Chamfer(f32),
}

/// The hatch grid: the distance between lines and their stroke weight.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hatch {
    pitch: f32,
    weight: Weight,
}

/// The corner and fill the selection's pours are drawn with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PourLook {
    corner: Corner,
    hatch: Option<Hatch>,
}

impl PourLook {
    /// The look of `f`'s pours: sharp and solid where the selection differs.
    pub(super) fn of(f: &ZoneFacts) -> Self {
        let size = f
            .corner_size
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(CORNER_STAND_IN_MM);
        let size = (size as f32 * VIEW_PER_MM).clamp(CORNER_VIEW_RANGE.0, CORNER_VIEW_RANGE.1);
        let corner = match f.corners {
            Some(PourCorners::Rounded) => Corner::Rounded(size),
            Some(PourCorners::Chamfer) => Corner::Chamfer(size),
            Some(PourCorners::Sharp) | None => Corner::Sharp,
        };
        let hatch = (f.fill_mode == Some(PourFillMode::Hatched)).then(|| {
            let positive = |v: Option<f64>, default: f64| {
                v.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(default)
            };
            let width = positive(f.hatch_width, HATCH_WIDTH_DEFAULT_MM);
            let gap = positive(f.hatch_gap, HATCH_GAP_DEFAULT_MM);
            Hatch {
                pitch: ((width + gap) as f32 * VIEW_PER_MM)
                    .clamp(HATCH_PITCH_RANGE.0, HATCH_PITCH_RANGE.1),
                weight: weight_of(width),
            }
        });
        Self { corner, hatch }
    }

    /// Whether the fill is drawn as a hatch.
    pub(super) fn is_hatched(&self) -> bool {
        self.hatch.is_some()
    }

    /// The pour's edge from the top right, round the drawn corner, to the
    /// bottom left of `area`.
    pub(super) fn path(&self, area: Rectangle) -> Vec<Point> {
        let (left, top) = (area.x, area.y);
        let mut points = vec![Point::new(left + area.width, top)];
        match self.corner {
            Corner::Sharp => points.push(Point::new(left, top)),
            Corner::Chamfer(c) => {
                points.push(Point::new(left + c, top));
                points.push(Point::new(left, top + c));
            }
            Corner::Rounded(c) => {
                let centre = Point::new(left + c, top + c);
                for step in 0..=ARC_STEPS {
                    let angle = -std::f32::consts::FRAC_PI_2
                        - std::f32::consts::FRAC_PI_2 * step as f32 / ARC_STEPS as f32;
                    points.push(Point::new(
                        centre.x + c * angle.cos(),
                        centre.y + c * angle.sin(),
                    ));
                }
            }
        }
        points.push(Point::new(left, area.y + area.height));
        points
    }

    /// The fill of `area`: one tinted polygon, or the hatch grid, each part
    /// linked to `fields`.
    pub(super) fn fill(&self, area: Rectangle, paint: Paint, fields: &[FieldId]) -> Vec<Part> {
        let parts = match self.hatch {
            None => vec![self.solid(area, paint)],
            Some(hatch) => self.grid(area, paint, hatch),
        };
        parts
            .into_iter()
            .map(|p| p.linked_all(fields.iter().cloned()))
            .collect()
    }

    fn solid(&self, area: Rectangle, paint: Paint) -> Part {
        let mut points = self.path(area);
        points.push(Point::new(area.x + area.width, area.y + area.height));
        Part::new(
            Primitive::Polyline {
                points,
                is_closed: true,
            },
            Style::filled(paint, Tint::Body),
        )
    }

    /// Horizontal and vertical lines across `area`, cut short at the corner.
    fn grid(&self, area: Rectangle, paint: Paint, hatch: Hatch) -> Vec<Part> {
        let (right, bottom) = (area.x + area.width, area.y + area.height);
        let style = Style::outline(Ink::Secondary, hatch.weight).with_stroke_paint(paint);
        let line = |from: Point, to: Point| Part::new(Primitive::Line { from, to }, style);
        let mut parts = Vec::new();
        let mut y = area.y + hatch.pitch;
        while y < bottom {
            let x = area.x + self.inset(y - area.y);
            parts.push(line(Point::new(x, y), Point::new(right, y)));
            y += hatch.pitch;
        }
        let mut x = area.x + hatch.pitch;
        while x < right {
            let y = area.y + self.inset(x - area.x);
            parts.push(line(Point::new(x, y), Point::new(x, bottom)));
            x += hatch.pitch;
        }
        parts
    }

    /// How far the corner cuts in from the edge at `d` along the other edge.
    fn inset(&self, d: f32) -> f32 {
        match self.corner {
            Corner::Sharp => 0.0,
            Corner::Chamfer(c) => (c - d).max(0.0),
            Corner::Rounded(c) if d >= c => 0.0,
            Corner::Rounded(c) => c - (c * c - (c - d) * (c - d)).max(0.0).sqrt(),
        }
    }
}

/// The stroke weight standing for a hatch line `width_mm` wide.
fn weight_of(width_mm: f64) -> Weight {
    match width_mm {
        w if w < 0.15 => Weight::Hairline,
        w if w < 0.25 => Weight::Thin,
        w if w < 0.5 => Weight::Regular,
        _ => Weight::Heavy,
    }
}

#[cfg(test)]
mod tests {
    use iced::Size;

    use super::*;

    fn area() -> Rectangle {
        Rectangle::new(Point::new(20.0, 18.0), Size::new(244.0, 100.0))
    }

    fn look(corner: Corner, hatch: bool) -> PourLook {
        PourLook {
            corner,
            hatch: hatch.then_some(Hatch {
                pitch: 16.0,
                weight: Weight::Regular,
            }),
        }
    }

    #[test]
    fn a_sharp_corner_is_one_point_and_a_chamfer_or_round_is_more() {
        assert_eq!(look(Corner::Sharp, false).path(area()).len(), 3);
        assert_eq!(look(Corner::Chamfer(20.0), false).path(area()).len(), 4);
        // The two straight ends plus the arc's ARC_STEPS + 1 points.
        assert_eq!(
            look(Corner::Rounded(20.0), false).path(area()).len(),
            ARC_STEPS + 3
        );
    }

    #[test]
    fn the_solid_fill_follows_the_corner_path() {
        let rounded = look(Corner::Rounded(20.0), false);
        let fill = rounded.fill(area(), Paint::Ink(Ink::Secondary), &[]);
        let Primitive::Polyline { points, is_closed } = &fill[0].primitive else {
            panic!("a polygon fill");
        };
        assert!(*is_closed);
        assert_eq!(points.len(), rounded.path(area()).len() + 1);
    }

    #[test]
    fn a_hatched_fill_is_lines_and_no_solid_area() {
        let hatched = look(Corner::Sharp, true);
        let fill = hatched.fill(area(), Paint::Ink(Ink::Secondary), &[]);
        assert!(fill.len() > 4);
        assert!(
            fill.iter()
                .all(|p| matches!(p.primitive, Primitive::Line { .. }))
        );
    }

    #[test]
    fn a_hatch_line_stops_at_the_cut_corner() {
        let hatched = look(Corner::Chamfer(30.0), true);
        let fill = hatched.fill(area(), Paint::Ink(Ink::Secondary), &[]);
        let Primitive::Line { from, .. } = &fill[0].primitive else {
            panic!("a line");
        };
        // The first row, 16 below the top, starts 14 in from the left edge.
        assert!((from.x - (area().x + 14.0)).abs() < 1e-3);
    }
}
