//! The line-art drawing at the head of the board's Grid popover (#2698,
//! mockup row 6): the board's one grid as dots, its snap points as crosses, a
//! pitch callout, and a track in the active layer's colour whose end the snap
//! takes off the pointer onto the nearest grid point. A switched-off grid or
//! snap drops out of the drawing. No handle, no editing on the drawing: the
//! presets and the Custom… field under it are where the pitch is set.

use iced::{Color, Point, Rectangle};
use signex_i18n::{I18n, ids, t};
use signex_widgets::property_illustration::{
    Callout, FieldId, Illustration, Ink, Paint, Part, Primitive, Style, Tint, Weight,
};

/// Feature switches: a part that needs one is dropped while it is off.
const VISIBLE_ON: FieldId = FieldId::new("board-grid.visible");
const SNAP_ON: FieldId = FieldId::new("board-grid.snap");

/// What the drawing shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct GridDrawing {
    pub pitch_mm: f32,
    pub visible: bool,
    pub snap: bool,
    /// The active layer's colour: the track is drawn in it.
    pub track: Color,
}

// The drawing, in view units (about one logical px each at the card width).
const VIEW_W: f32 = 300.0;
const VIEW_H: f32 = 96.0;
/// Height of the drawing, in captions.
const DRAWING_HEIGHT_EM: f32 = 8.0;
/// View units per mm: a 0.25 mm pitch is 10 units, 1.27 mm is 51.
const UNITS_PER_MM: f32 = 40.0;
/// The finest pitch drawn, so a fine grid cannot flood the drawing.
const MIN_PITCH_UNITS: f32 = 6.0;
/// Where the grid starts, and how far it reaches.
const GRID_ORIGIN: Point = Point::new(12.0, 24.0);
const GRID_RIGHT: f32 = 206.0;
const GRID_BOTTOM: f32 = 86.0;
/// The callout line above the grid.
const CALLOUT_Y: f32 = 10.0;
/// The pad the track runs to.
const PAD: Rectangle = Rectangle {
    x: 240.0,
    y: 38.0,
    width: 34.0,
    height: 30.0,
};
/// The pointer the track end is snapped from: off every grid on purpose.
const POINTER: Point = Point::new(171.3, 57.4);
/// Where the track starts.
const TRACK_START_X: f32 = 40.0;

/// A pitch in view units.
fn pitch_units(mm: f32) -> f32 {
    (mm * UNITS_PER_MM).max(MIN_PITCH_UNITS)
}

/// The grid points at `pitch` view units inside the grid area.
fn grid_points(pitch: f32) -> impl Iterator<Item = Point> {
    let columns = ((GRID_RIGHT - GRID_ORIGIN.x) / pitch).floor() as usize;
    let rows = ((GRID_BOTTOM - GRID_ORIGIN.y) / pitch).floor() as usize;
    (0..=rows).flat_map(move |j| {
        (0..=columns).map(move |i| {
            Point::new(
                GRID_ORIGIN.x + i as f32 * pitch,
                GRID_ORIGIN.y + j as f32 * pitch,
            )
        })
    })
}

/// Where the track ends: on the grid point nearest the pointer while
/// snapping, else at the pointer.
fn track_end(d: &GridDrawing) -> Point {
    if !d.snap {
        return POINTER;
    }
    let pitch = pitch_units(d.pitch_mm);
    let snap = |v: f32, origin: f32| origin + ((v - origin) / pitch).round() * pitch;
    Point::new(
        snap(POINTER.x, GRID_ORIGIN.x),
        snap(POINTER.y, GRID_ORIGIN.y),
    )
}

/// A small cross centred on `at`.
fn cross(at: Point, half: f32, style: Style) -> [Part; 2] {
    [
        Part::new(
            Primitive::Line {
                from: Point::new(at.x - half, at.y),
                to: Point::new(at.x + half, at.y),
            },
            style,
        ),
        Part::new(
            Primitive::Line {
                from: Point::new(at.x, at.y - half),
                to: Point::new(at.x, at.y + half),
            },
            style,
        ),
    ]
}

/// The drawing of `d`: what is on draws, what is off drops out.
pub(super) fn illustration(d: &GridDrawing, i18n: &I18n) -> Illustration {
    let pitch = pitch_units(d.pitch_mm);
    let dot = Style::filled(Paint::Ink(Ink::Rule), Tint::Solid);
    let dots = grid_points(pitch).map(move |p| {
        Part::new(
            Primitive::Circle {
                center: p,
                radius: 1.2,
            },
            dot,
        )
        .requires(VISIBLE_ON)
    });
    let crosses = grid_points(pitch).flat_map(|p| {
        cross(p, 2.5, Style::outline(Ink::Tertiary, Weight::Thin))
            .map(|part| part.requires(SNAP_ON))
    });
    let mut parts: Vec<Part> = dots.chain(crosses).collect();
    let label = t!(i18n, ids::BOARD_STATUS_GRID_PRESET, "value" => format!("{:.3}", d.pitch_mm));
    let (from, to) = (
        Point::new(GRID_ORIGIN.x, CALLOUT_Y),
        Point::new(GRID_ORIGIN.x + pitch, CALLOUT_Y),
    );
    parts.push(Part::callout(
        Callout::new(from, to)
            .label(label)
            .extension(GRID_ORIGIN, from)
            .extension(Point::new(GRID_ORIGIN.x + pitch, GRID_ORIGIN.y), to),
    ));
    // The pad, in the layer's colour, with its edge.
    parts.push(Part::new(
        Primitive::Rect { rect: PAD },
        Style::edge()
            .with_fill(Paint::Document(d.track), Tint::Body),
    ));
    // The pointer, and the snap that took the track end off it.
    let end = track_end(d);
    parts.extend(cross(POINTER, 2.0, Style::outline(Ink::Faint, Weight::Hairline)));
    if end != POINTER {
        parts.push(Part::new(
            Primitive::Line {
                from: POINTER,
                to: end,
            },
            Style::dashed(),
        ));
    }
    parts.push(Part::new(
        Primitive::Line {
            from: Point::new(TRACK_START_X, end.y),
            to: end,
        },
        Style::outline(Ink::Secondary, Weight::Heavy)
            .with_stroke_paint(Paint::Document(d.track)),
    ));
    Illustration::new(VIEW_W, VIEW_H)
        .height_em(DRAWING_HEIGHT_EM)
        .parts(parts)
        .feature(VISIBLE_ON, d.visible)
        .feature(SNAP_ON, d.snap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawing() -> GridDrawing {
        GridDrawing {
            pitch_mm: 0.5,
            visible: true,
            snap: true,
            track: Color::from_rgb(0.8, 0.25, 0.25),
        }
    }

    fn drawn_needing(ill: &Illustration, feature: &FieldId) -> usize {
        ill.visible_parts()
            .filter(|p| p.requires.as_ref() == Some(feature))
            .count()
    }

    /// With the grid shown and snap on, the dots and the crosses draw.
    #[test]
    fn a_shown_grid_with_snap_draws_dots_and_crosses() {
        let ill = illustration(&drawing(), &I18n::en_us());
        assert!(drawn_needing(&ill, &VISIBLE_ON) > 1);
        assert!(drawn_needing(&ill, &SNAP_ON) > 1);
    }

    /// A hidden grid drops its dots; snap off drops its crosses.
    #[test]
    fn a_switched_off_feature_drops_out() {
        let i18n = I18n::en_us();
        let hidden = GridDrawing {
            visible: false,
            ..drawing()
        };
        let ill = illustration(&hidden, &i18n);
        assert_eq!(drawn_needing(&ill, &VISIBLE_ON), 0);
        assert!(drawn_needing(&ill, &SNAP_ON) > 0);
        let free = GridDrawing {
            snap: false,
            ..drawing()
        };
        let ill = illustration(&free, &i18n);
        assert_eq!(drawn_needing(&ill, &SNAP_ON), 0);
        assert!(drawn_needing(&ill, &VISIBLE_ON) > 0);
    }

    /// A finer pitch draws more dots: the drawing follows the board's grid.
    #[test]
    fn a_finer_pitch_draws_more_dots() {
        let i18n = I18n::en_us();
        let coarse = illustration(&drawing(), &i18n);
        let fine = illustration(
            &GridDrawing {
                pitch_mm: 0.25,
                ..drawing()
            },
            &i18n,
        );
        assert!(drawn_needing(&fine, &VISIBLE_ON) > drawn_needing(&coarse, &VISIBLE_ON));
    }

    /// Snapping, the track ends on a grid point; free, at the pointer.
    #[test]
    fn the_track_end_snaps_as_the_switch_says() {
        let d = drawing();
        let end = track_end(&d);
        let pitch = pitch_units(d.pitch_mm);
        for (v, origin) in [(end.x, GRID_ORIGIN.x), (end.y, GRID_ORIGIN.y)] {
            let steps = (v - origin) / pitch;
            assert!((steps - steps.round()).abs() < 1e-3, "{end:?}");
        }
        assert_ne!(end, POINTER);
        let free = GridDrawing {
            snap: false,
            ..d
        };
        assert_eq!(track_end(&free), POINTER);
    }

    /// The track is drawn in the active layer's colour.
    #[test]
    fn the_track_takes_the_layer_colour() {
        let d = drawing();
        let ill = illustration(&d, &I18n::en_us());
        let coloured = ill.visible_parts().any(|p| {
            p.style
                .stroke
                .is_some_and(|s| s.paint == Paint::Document(d.track))
        });
        assert!(coloured);
    }
}
