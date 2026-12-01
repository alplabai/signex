//! Where the next object goes (#2532): the Position X / Y fields of the
//! pre-placement form, a wire's Start and End, and the anchor the label
//! justification grid names. A typed coordinate wins over the cursor until
//! the object is placed; an untyped one follows the cursor.

use signex_i18n::{MessageId, ids};
use signex_types::measure::storable_coordinate_mm;
use signex_types::schematic::{HAlign, Point, VAlign};

/// One editable coordinate of the form. The wire tool's Start is `X` / `Y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PositionField {
    X,
    Y,
    EndX,
    EndY,
}

impl PositionField {
    pub const ALL: [Self; 4] = [Self::X, Self::Y, Self::EndX, Self::EndY];

    fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::EndX => 2,
            Self::EndY => 3,
        }
    }

    /// A Y coordinate: shown and typed from the sheet's page origin (#2034).
    pub fn is_y(self) -> bool {
        matches!(self, Self::Y | Self::EndY)
    }
}

/// How the text of a coordinate field reads as a stored sheet value: in the
/// panel's unit, Y from the sheet's page origin. Read at each use, so a
/// unit or origin change re-reads a typed field (#2640).
pub trait CoordinateReader {
    fn read_coordinate(&self, field: PositionField, text: &str) -> Option<f64>;
}

impl CoordinateReader for crate::panels::PanelContext {
    fn read_coordinate(&self, field: PositionField, text: &str) -> Option<f64> {
        let mm = signex_widgets::LengthFormat::new(&self.i18n, self.unit).parse(text)?;
        Some(if field.is_y() { self.shown_y(mm) } else { mm })
    }
}

impl crate::panels::PanelContext {
    /// The stored value the typed `field` of the Tab form stands for now.
    pub fn typed_coordinate(&self, field: PositionField) -> Option<f64> {
        (self.pre_placement.as_ref()).and_then(|pp| pp.position.value(field, self))
    }
}

/// What the Location rows hold beyond the cursor: the text of each field as
/// typed, the last text of each that read as a length (what the field
/// stands for, read again at each use), and the point a wire being drawn
/// starts from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlacementPosition {
    accepted: [Option<String>; 4],
    drafts: [Option<String>; 4],
    /// Fields whose text does not read as a length: OK is refused while
    /// one is, so nothing is placed at a coordinate the field does not show.
    invalid: [bool; 4],
    /// The anchor of the wire being drawn, when one is; the Start fields
    /// show it until a Start coordinate is typed.
    pub wire_anchor: Option<Point>,
}

impl PlacementPosition {
    /// The typed coordinate of `field` as `read` reads it now, a stored
    /// sheet value.
    pub fn value<R: CoordinateReader + ?Sized>(
        &self,
        field: PositionField,
        read: &R,
    ) -> Option<f64> {
        let text = self.accepted[field.index()].as_deref()?;
        read.read_coordinate(field, text)
    }

    /// Whether `field` is typed and stands for a coordinate the file cannot
    /// store, or no longer reads (#2640).
    pub fn is_unstorable<R: CoordinateReader + ?Sized>(
        &self,
        field: PositionField,
        read: &R,
    ) -> bool {
        let stored = self.value(field, read).and_then(storable_coordinate_mm);
        self.accepted[field.index()].is_some() && stored.is_none()
    }

    /// Whether any field [`is_unstorable`](Self::is_unstorable): OK is
    /// refused while one is.
    pub fn has_unstorable<R: CoordinateReader + ?Sized>(&self, read: &R) -> bool {
        (PositionField::ALL.into_iter()).any(|field| self.is_unstorable(field, read))
    }

    /// The text of `field` while it is being typed.
    pub fn draft(&self, field: PositionField) -> Option<&str> {
        self.drafts[field.index()].as_deref()
    }

    /// Whether any coordinate is typed: OK then places at the typed point,
    /// or is refused while a field does not read.
    pub fn is_typed(&self) -> bool {
        self.accepted.iter().any(Option::is_some) || self.has_invalid()
    }

    /// Whether the text of `field` does not read as a length.
    pub fn is_invalid(&self, field: PositionField) -> bool {
        self.invalid[field.index()]
    }

    /// Whether any field's text does not read as a length.
    pub fn has_invalid(&self) -> bool {
        self.invalid.iter().any(|bad| *bad)
    }

    /// `text` typed into `field`; `reads` when it reads as a length. An
    /// emptied field follows the cursor again; text that does not read
    /// keeps the last text that did but marks the field invalid.
    pub fn typed(&mut self, field: PositionField, text: String, reads: bool) {
        let i = field.index();
        let empty = text.trim().is_empty();
        if empty {
            self.accepted[i] = None;
        } else if reads {
            self.accepted[i] = Some(text.clone());
        }
        self.invalid[i] = !empty && !reads;
        self.drafts[i] = Some(text);
    }

    /// Forget every typed coordinate: the next object starts from the cursor.
    pub fn clear_typed(&mut self) {
        self.accepted = Default::default();
        self.drafts = Default::default();
        self.invalid = [false; 4];
    }

    /// The point the object (or a wire's Start) is placed at: the typed
    /// coordinates, as `read` reads them, over `fallback`.
    pub fn start<R: CoordinateReader + ?Sized>(&self, fallback: Point, read: &R) -> Point {
        Point::new(
            self.value(PositionField::X, read).unwrap_or(fallback.x),
            self.value(PositionField::Y, read).unwrap_or(fallback.y),
        )
    }

    /// A wire's End: the typed coordinates over `fallback`.
    pub fn end<R: CoordinateReader + ?Sized>(&self, fallback: Point, read: &R) -> Point {
        Point::new(
            self.value(PositionField::EndX, read).unwrap_or(fallback.x),
            self.value(PositionField::EndY, read).unwrap_or(fallback.y),
        )
    }

    /// A wire's Start before any typing: the anchor of the wire being drawn,
    /// else `cursor`.
    pub fn live_start<R: CoordinateReader + ?Sized>(&self, cursor: Point, read: &R) -> Point {
        self.start(self.wire_anchor.unwrap_or(cursor), read)
    }
}

/// Messages of the Location rows and the justification grid.
#[derive(Debug, Clone, PartialEq)]
pub enum PrePlacementPositionMsg {
    /// A keystroke in a coordinate field: the text as it now reads.
    FieldTyped(PositionField, String),
    /// A cell of the justification grid was picked.
    AnchorPicked(HAlign, VAlign),
}

/// The length of the wire from `start` to `end`, in mm.
pub fn wire_length(start: Point, end: Point) -> f64 {
    (end.x - start.x).hypot(end.y - start.y)
}

/// The rows of the justification grid, top to bottom, and the columns.
pub const ANCHOR_ROWS: [VAlign; 3] = [VAlign::Top, VAlign::Center, VAlign::Bottom];
pub const ANCHOR_COLUMNS: [HAlign; 3] = [HAlign::Left, HAlign::Center, HAlign::Right];

/// The catalog name of the anchor (`h`, `v`), as the grid caption says it.
pub fn anchor_name(h: HAlign, v: VAlign) -> MessageId {
    match (v, h) {
        (VAlign::Top, HAlign::Left) => ids::PROPERTIES_ANCHOR_TOP_LEFT,
        (VAlign::Top, HAlign::Center) => ids::PROPERTIES_ANCHOR_TOP,
        (VAlign::Top, HAlign::Right) => ids::PROPERTIES_ANCHOR_TOP_RIGHT,
        (VAlign::Center, HAlign::Left) => ids::PROPERTIES_ANCHOR_LEFT,
        (VAlign::Center, HAlign::Center) => ids::PROPERTIES_ANCHOR_CENTER,
        (VAlign::Center, HAlign::Right) => ids::PROPERTIES_ANCHOR_RIGHT,
        (VAlign::Bottom, HAlign::Left) => ids::PROPERTIES_ANCHOR_BOTTOM_LEFT,
        (VAlign::Bottom, HAlign::Center) => ids::PROPERTIES_ANCHOR_BOTTOM,
        (VAlign::Bottom, HAlign::Right) => ids::PROPERTIES_ANCHOR_BOTTOM_RIGHT,
    }
}

pub use crate::panels::rotation_steps::{ROTATION_STEPS, exact_rotation_step as rotation_step};

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a field's text as plain mm, Y as typed.
    struct Plain;

    impl CoordinateReader for Plain {
        fn read_coordinate(&self, _: PositionField, text: &str) -> Option<f64> {
            text.trim().parse().ok()
        }
    }

    /// Reads a field's text in mil, as a panel switched to mil does.
    struct Mil;

    impl CoordinateReader for Mil {
        fn read_coordinate(&self, _: PositionField, text: &str) -> Option<f64> {
            text.trim().parse::<f64>().ok().map(|mil| mil * 0.0254)
        }
    }

    #[test]
    fn a_typed_coordinate_wins_over_the_cursor_until_cleared() {
        let mut pos = PlacementPosition::default();
        let cursor = Point::new(1.0, 2.0);
        assert!(!pos.is_typed());
        assert_eq!(pos.start(cursor, &Plain), cursor);
        pos.typed(PositionField::X, "10.5".into(), true);
        assert!(pos.is_typed());
        assert_eq!(pos.start(cursor, &Plain), Point::new(10.5, 2.0));
        assert_eq!(pos.draft(PositionField::X), Some("10.5"));
        pos.clear_typed();
        assert!(!pos.is_typed());
        assert_eq!(pos.draft(PositionField::X), None);
        assert_eq!(pos.start(cursor, &Plain), cursor);
    }

    #[test]
    fn text_that_does_not_read_keeps_the_last_value_and_empty_follows_the_cursor() {
        let mut pos = PlacementPosition::default();
        pos.typed(PositionField::EndY, "4".into(), true);
        pos.typed(PositionField::EndY, "4x".into(), false);
        assert_eq!(pos.value(PositionField::EndY, &Plain), Some(4.0));
        assert_eq!(pos.draft(PositionField::EndY), Some("4x"));
        pos.typed(PositionField::EndY, " ".into(), false);
        assert_eq!(pos.value(PositionField::EndY, &Plain), None);
        assert!(!pos.is_typed());
    }

    /// "12a" marks its field invalid (OK is refused) until it reads again,
    /// even with no earlier value to keep.
    #[test]
    fn text_that_does_not_read_marks_the_field_invalid() {
        let mut pos = PlacementPosition::default();
        pos.typed(PositionField::X, "12a".into(), false);
        assert!(pos.is_invalid(PositionField::X) && pos.has_invalid());
        assert!(pos.is_typed(), "OK must answer, not place at the cursor");
        assert_eq!(pos.value(PositionField::X, &Plain), None);
        pos.typed(PositionField::X, "12".into(), true);
        assert!(!pos.has_invalid());
        pos.typed(PositionField::Y, "x".into(), false);
        pos.clear_typed();
        assert!(!pos.has_invalid());
    }

    /// #2640: the typed text is what is kept, so it is read again in the
    /// unit of the moment: 200 typed in mm stands for 5.08 mm in mil.
    #[test]
    fn a_typed_field_is_read_again_in_the_unit_of_the_moment() {
        let mut pos = PlacementPosition::default();
        pos.typed(PositionField::X, "200".into(), true);
        assert_eq!(pos.value(PositionField::X, &Plain), Some(200.0));
        let in_mil = pos.value(PositionField::X, &Mil).expect("reads");
        assert!((in_mil - 5.08).abs() < 1e-9, "{in_mil}");
        assert_eq!(pos.draft(PositionField::X), Some("200"));
    }

    /// #2640: a coordinate the file cannot store refuses OK; one it can
    /// does not.
    #[test]
    fn a_coordinate_past_the_files_range_is_unstorable() {
        let mut pos = PlacementPosition::default();
        pos.typed(PositionField::X, "200".into(), true);
        assert!(!pos.has_unstorable(&Plain));
        pos.typed(PositionField::EndY, "1e13".into(), true);
        assert!(pos.has_unstorable(&Plain));
        pos.typed(PositionField::EndY, "".into(), false);
        assert!(!pos.has_unstorable(&Plain));
    }

    #[test]
    fn a_wire_start_is_its_anchor_until_typed() {
        let mut pos = PlacementPosition {
            wire_anchor: Some(Point::new(5.0, 6.0)),
            ..Default::default()
        };
        let cursor = Point::new(9.0, 9.0);
        assert_eq!(pos.live_start(cursor, &Plain), Point::new(5.0, 6.0));
        pos.typed(PositionField::Y, "7".into(), true);
        assert_eq!(pos.live_start(cursor, &Plain), Point::new(5.0, 7.0));
        pos.wire_anchor = None;
        assert_eq!(pos.live_start(cursor, &Plain), Point::new(9.0, 7.0));
        assert_eq!(pos.end(cursor, &Plain), cursor);
    }

    #[test]
    fn length_is_derived_from_start_and_end() {
        let len = wire_length(Point::new(88.9, 63.5), Point::new(114.3, 63.5));
        assert!((len - 25.4).abs() < 1e-9);
        assert!((wire_length(Point::new(0.0, 0.0), Point::new(3.0, 4.0)) - 5.0).abs() < 1e-12);
    }

    #[test]
    fn only_y_fields_go_through_the_page_origin() {
        assert!(PositionField::Y.is_y() && PositionField::EndY.is_y());
        assert!(!PositionField::X.is_y() && !PositionField::EndX.is_y());
    }

    #[test]
    fn every_grid_cell_names_a_different_anchor() {
        let mut names = Vec::new();
        for v in ANCHOR_ROWS {
            for h in ANCHOR_COLUMNS {
                names.push(anchor_name(h, v));
            }
        }
        let mut unique = names.clone();
        unique.sort_by_key(|id| id.as_str());
        unique.dedup();
        assert_eq!(unique.len(), 9);
        assert_eq!(
            anchor_name(HAlign::Left, VAlign::Bottom),
            ids::PROPERTIES_ANCHOR_BOTTOM_LEFT
        );
    }

    #[test]
    fn rotation_marks_the_quarter_turn_it_rounds_to() {
        assert_eq!(rotation_step(89.9999), Some(90.0));
        assert_eq!(rotation_step(0.0), Some(0.0));
        assert_eq!(rotation_step(-90.0), Some(270.0));
        assert_eq!(rotation_step(360.0), Some(0.0));
        assert_eq!(rotation_step(45.0), None);
    }
}
