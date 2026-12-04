//! Geometry of the tool-name chip that follows the placement cursor.
//! One home for the numbers so the chip and its text cannot drift.

use iced::{Point, Rectangle, Size};

/// Chip offset from the cursor landing point.
const OFFSET: Point = Point::new(14.0, -16.0);
/// Estimated advance of one glyph at [`FONT_SIZE`] in the HUD font.
const CHAR_ADVANCE: f32 = 7.0;
/// Chip width not accounted for by glyphs (side padding).
const WIDTH_PAD: f32 = 10.0;
const HEIGHT: f32 = 16.0;
/// Chip origin sits this far up-left of the tag origin.
const CHIP_BLEED: f32 = 2.0;
/// Text origin inside the tag.
const TEXT_INSET: Point = Point::new(3.0, 1.0);
pub(super) const FONT_SIZE: f32 = 11.0;

pub(super) struct HudTag {
    pub(super) chip: Rectangle,
    pub(super) text_origin: Point,
}

pub(super) fn layout(cursor: Point, label: &str) -> HudTag {
    let tag = Point::new(cursor.x + OFFSET.x, cursor.y + OFFSET.y);
    let width = label.chars().count() as f32 * CHAR_ADVANCE + WIDTH_PAD;
    HudTag {
        chip: Rectangle::new(
            Point::new(tag.x - CHIP_BLEED, tag.y - CHIP_BLEED),
            Size::new(width, HEIGHT),
        ),
        text_origin: Point::new(tag.x + TEXT_INSET.x, tag.y + TEXT_INSET.y),
    }
}

/// [`layout`] kept inside a canvas `area` big (#3496): a chip that would
/// pass the right edge sits left of the cursor, one that would pass the
/// top sits below it, and what still sticks out is pushed back in.
pub(super) fn layout_within(cursor: Point, label: &str, area: Size) -> HudTag {
    let tag = layout(cursor, label);
    let chip = tag.chip;
    let mut x = chip.x;
    let mut y = chip.y;
    if chip.x + chip.width > area.width {
        // Mirror the chip about the cursor: its right edge where its left was.
        x = cursor.x - (OFFSET.x - CHIP_BLEED) - chip.width;
    }
    if chip.y < 0.0 {
        // Mirror it below: its top where its bottom was.
        y = cursor.y - (OFFSET.y + HEIGHT - CHIP_BLEED);
    }
    x = x.min(area.width - chip.width).max(0.0);
    y = y.min(area.height - chip.height).max(0.0);
    let (dx, dy) = (x - chip.x, y - chip.y);
    HudTag {
        chip: Rectangle::new(Point::new(x, y), chip.size()),
        text_origin: Point::new(tag.text_origin.x + dx, tag.text_origin.y + dy),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pre-#1495 literals, spelled out.
    fn legacy(cursor: Point, label: &str) -> (Rectangle, Point) {
        let tag_x = cursor.x + 14.0;
        let tag_y = cursor.y - 16.0;
        let tag_w = (label.chars().count() as f32) * 7.0 + 10.0;
        (
            Rectangle::new(Point::new(tag_x - 2.0, tag_y - 2.0), Size::new(tag_w, 16.0)),
            Point::new(tag_x + 3.0, tag_y + 1.0),
        )
    }

    #[test]
    fn hud_tag_matches_the_old_literals() {
        for label in ["", "Wire", "Place Power Port", "Netzeichen"] {
            let cursor = Point::new(120.5, 64.25);
            let tag = layout(cursor, label);
            let (chip, text) = legacy(cursor, label);
            assert_eq!(tag.chip, chip, "{label}");
            assert_eq!(tag.text_origin, text, "{label}");
        }
        assert_eq!(FONT_SIZE, 11.0);
    }

    const AREA: Size = Size {
        width: 800.0,
        height: 600.0,
    };

    fn inside(chip: Rectangle) -> bool {
        chip.x >= 0.0
            && chip.y >= 0.0
            && chip.x + chip.width <= AREA.width
            && chip.y + chip.height <= AREA.height
    }

    /// The text keeps its place on the chip, wherever the chip goes.
    fn text_follows(tag: &HudTag) {
        assert_eq!(
            tag.text_origin - tag.chip.position(),
            iced::Vector::new(CHIP_BLEED + TEXT_INSET.x, CHIP_BLEED + TEXT_INSET.y)
        );
    }

    #[test]
    fn a_tag_with_room_is_where_it_always_was() {
        let cursor = Point::new(400.0, 300.0);
        let tag = layout_within(cursor, "Wire", AREA);
        let free = layout(cursor, "Wire");
        assert_eq!(tag.chip, free.chip);
        assert_eq!(tag.text_origin, free.text_origin);
    }

    /// #3496: the tag at the right edge sits left of the cursor, not cut
    /// off where the canvas meets the dock.
    #[test]
    fn a_tag_at_the_right_edge_flips_left_of_the_cursor() {
        let cursor = Point::new(795.0, 300.0);
        let tag = layout_within(cursor, "Place Power Port", AREA);
        assert!(inside(tag.chip), "{:?}", tag.chip);
        assert!(
            tag.chip.x + tag.chip.width <= cursor.x,
            "left of the cursor"
        );
        assert_eq!(tag.chip.y, layout(cursor, "x").chip.y, "same height");
        text_follows(&tag);
    }

    #[test]
    fn a_tag_at_the_top_edge_flips_below_the_cursor() {
        let cursor = Point::new(400.0, 4.0);
        let tag = layout_within(cursor, "Wire", AREA);
        assert!(inside(tag.chip), "{:?}", tag.chip);
        assert!(tag.chip.y >= cursor.y, "below the cursor");
        text_follows(&tag);
    }

    #[test]
    fn a_tag_in_the_top_right_corner_flips_both_ways() {
        let cursor = Point::new(799.0, 0.0);
        let tag = layout_within(cursor, "Wire", AREA);
        assert!(inside(tag.chip), "{:?}", tag.chip);
        assert!(tag.chip.x + tag.chip.width <= cursor.x && tag.chip.y >= cursor.y);
        text_follows(&tag);
    }

    /// A chip wider than the canvas, or a cursor the flip cannot help, is
    /// pushed back in as far as it goes.
    #[test]
    fn what_the_flip_cannot_fit_is_clamped() {
        let tag = layout_within(Point::new(3.0, 598.0), "Wire", AREA);
        assert!(inside(tag.chip), "{:?}", tag.chip);
        let narrow = Size::new(40.0, 600.0);
        let tag = layout_within(Point::new(20.0, 300.0), "Place Power Port", narrow);
        assert_eq!(
            tag.chip.x, 0.0,
            "a chip wider than the canvas starts at its left"
        );
        text_follows(&tag);
    }
}
