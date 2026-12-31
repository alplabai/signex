//! Matched length skew (#4388): the longest and the shortest net of a
//! length group as two tracks from one start, with the skew arrow between
//! their ends. The tracks are not to scale; only the skew follows the
//! value.

use iced::{Point, Vector};
use signex_drc_dsl::table::LimitField;
use signex_i18n::ids;
use signex_widgets::dimension_label::LabelAnchor;
use signex_widgets::property_illustration::Weight;

use super::scene::{BoardInk, Handle, Scene, Values, rect};

const NOMINAL_SKEW_MM: f64 = 0.25;
/// View units per millimetre of skew, and the bounds the skew is kept in.
const SKEW_SCALE: f64 = 480.0;
const SKEW_UNITS: (f64, f64) = (16.0, 300.0);
const START_X: f32 = 60.0;
/// Where the longest net ends; the shortest ends the skew before it.
const LONG_END_X: f32 = 580.0;
const LONG_Y: f32 = 120.0;
const SHORT_Y: f32 = 200.0;
const TRACK_H: f32 = 14.0;
const ARROW_Y: f32 = 250.0;
const LABEL_Y: f32 = 282.0;

pub(super) fn scene(values: &Values, ink: BoardInk) -> Scene {
    let mut scene = Scene::new(ink);
    let field = LimitField::MaxSkew;
    let skew = values.size_or(field, NOMINAL_SKEW_MM);
    let skew_units = (skew * SKEW_SCALE).clamp(SKEW_UNITS.0, SKEW_UNITS.1);
    let short_end = LONG_END_X - skew_units as f32;
    let track = |scene: &mut Scene, y: f32, end: f32| {
        let r = rect(START_X, y - TRACK_H / 2.0, end - START_X, TRACK_H);
        scene.solid_rect(r, TRACK_H / 2.0, ink.copper);
    };
    track(&mut scene, LONG_Y, LONG_END_X);
    track(&mut scene, SHORT_Y, short_end);
    for x in [short_end, LONG_END_X] {
        scene.extension(Point::new(x, LONG_Y), Point::new(x, ARROW_Y + 8.0));
    }
    let (from, to) = (
        Point::new(short_end, ARROW_Y),
        Point::new(LONG_END_X, ARROW_Y),
    );
    scene.dimension(from, to);
    let middle = (short_end + LONG_END_X) / 2.0;
    scene.line(
        Point::new(middle, ARROW_Y + 4.0),
        Point::new(middle, LABEL_Y - 10.0),
        ink.dimension,
        Weight::Hairline,
    );
    scene.value(
        Some(field),
        ids::RULES_PREVIEW_CAP_SKEW,
        values.get(field),
        Point::new(middle, LABEL_Y),
        LabelAnchor::Middle,
        Some(Handle {
            at: from,
            axis: Vector::new(-1.0, 0.0),
            mm_per_unit: skew / skew_units,
        }),
    );
    scene.title(
        ids::RULES_PREVIEW_TITLE_MATCHED_LENGTH,
        ids::RULES_PREVIEW_NOTE_MATCHED_LENGTH,
    );
    scene
}
