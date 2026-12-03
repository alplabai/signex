//! #3402 (mockup row 171): a block's parts line is fitted inside the
//! block's outline at every width and shape, wraps onto a second line when
//! the block is tall enough, is cut with an ellipsis on its last line only
//! when it is still too long, and is refitted when the block is resized.
//! Block text is left-aligned at the mockup's 12 px inset.

use iced::{Color, Point, Size};
use signex_types::block_diagram::{
    Block, BlockDiagram, BlockFields, BlockShape, LinkState, SheetLink,
};

use super::canvas::CanvasLook;
use super::canvas_block::{
    BlockText, INSET_EMS, LINE_PITCH_EMS, PARTS_MAX_LINES, block_text, fitted, line_room,
    mono_width, wrapped,
};

const TEXT: f32 = 13.0;
const PARTS: f32 = TEXT * 0.8;
const LINE: &str = "U1 TPS54331 \u{b7} L1 10uH \u{2026} 8 parts";
const SHAPES: [BlockShape; 4] = [
    BlockShape::Rectangle,
    BlockShape::RoundedRectangle,
    BlockShape::Ellipse,
    BlockShape::Hexagon,
];
const WIDTHS: [f32; 7] = [20.0, 60.0, 100.0, 160.0, 240.0, 400.0, 800.0];

/// The shown line is the whole line or a start of it with an ellipsis, or
/// nothing.
fn is_start_of_line(shown: &str) -> bool {
    shown.is_empty()
        || shown == LINE
        || shown
            .strip_suffix('\u{2026}')
            .is_some_and(|kept| LINE.starts_with(kept))
}

#[test]
fn the_parts_line_fits_inside_the_outline_at_every_width_and_shape() {
    for shape in SHAPES {
        // Lines on the middle and part way to the bottom edge of a block
        // 120 px tall.
        for dy in [0.0, 30.0] {
            let mut kept_before = 0;
            for width in WIDTHS {
                let room = line_room(shape, Size::new(width, 120.0), dy, PARTS, TEXT);
                let shown = fitted(LINE, room, PARTS);
                let case = format!("{shape:?} {width} px at {dy}: {shown:?} in {room} px");
                assert!(
                    mono_width(&shown, PARTS) <= room || shown.is_empty(),
                    "{case}"
                );
                assert!(room < width, "the line keeps off the outline: {case}");
                assert!(is_start_of_line(&shown), "{case}");
                if mono_width(LINE, PARTS) <= room {
                    assert_eq!(shown, LINE, "a line that fits is whole: {case}");
                } else {
                    assert_ne!(shown, LINE, "a line too long is cut: {case}");
                }
                // A wider block shows no less of the line.
                let kept = shown.chars().count();
                assert!(kept >= kept_before, "{case}");
                kept_before = kept;
            }
        }
    }
}

#[test]
fn a_narrow_block_cuts_the_line_with_an_ellipsis_and_a_wide_one_shows_it_whole() {
    let size = |width| Size::new(width, 120.0);
    let room = |width| line_room(BlockShape::Rectangle, size(width), 0.0, PARTS, TEXT);
    assert_eq!(fitted(LINE, room(800.0), PARTS), LINE);
    let cut = fitted(LINE, room(100.0), PARTS);
    assert!(cut.ends_with('\u{2026}'), "{cut:?}");
    assert!(
        cut.chars().count() > 1,
        "some of the line still shows: {cut:?}"
    );
    // Resizing the block refits the line: narrower again, shorter again.
    let narrower = fitted(LINE, room(60.0), PARTS);
    assert!(
        narrower.chars().count() < cut.chars().count(),
        "{narrower:?}"
    );
    // No room even for the ellipsis: nothing is drawn.
    assert_eq!(fitted(LINE, 0.0, PARTS), "");
}

#[test]
fn a_rectangle_gives_the_line_its_width_less_the_inset_and_an_ellipse_less_towards_its_ends() {
    let block = Size::new(200.0, 120.0);
    // The mockup's 12 px inset at its 12 px body text: one body em.
    let inset = TEXT * 1.0;
    for dy in [0.0, 30.0, 55.0] {
        let room = line_room(BlockShape::Rectangle, block, dy, PARTS, TEXT);
        assert!((room - (200.0 - 2.0 * inset)).abs() < 1e-3, "{dy}: {room}");
    }
    let middle = line_room(BlockShape::Ellipse, block, 0.0, PARTS, TEXT);
    let lower = line_room(BlockShape::Ellipse, block, 40.0, PARTS, TEXT);
    assert!(lower < middle, "{lower} < {middle}");
    // A line touching the bottom of the ellipse has no room.
    assert_eq!(
        line_room(BlockShape::Ellipse, block, 60.0, PARTS, TEXT),
        0.0
    );
}

/// A parts line long enough to need more than two lines in a narrow block.
const LONG: &str = "U1 TPS54331 \u{b7} L1 10uH \u{b7} C1\u{2013}C4 \u{b7} R4 R5 \u{b7} D1 SS34 \u{b7} J1 J2 \u{2026} 14 parts";

/// `text` without its spaces and `·`, which a wrap may drop at a break.
fn kept(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, ' ' | '\u{b7}'))
        .collect()
}

/// `line` wrapped into `rooms`, checked: each line fits its room, only the
/// last may end in an ellipsis, and the lines read as the start of `line`,
/// all of it when nothing was left out.
fn check_wrap(line: &str, rooms: &[f32]) -> (Vec<String>, bool) {
    let (shown, is_cut) = wrapped(line, rooms, PARTS);
    let case = format!("{rooms:?}: {shown:?}");
    assert!(shown.len() <= rooms.len(), "{case}");
    for (i, text) in shown.iter().enumerate() {
        assert!(mono_width(text, PARTS) <= rooms[i], "line {i} fits: {case}");
        if i + 1 < shown.len() {
            assert!(!text.is_empty(), "{case}");
            assert!(!text.ends_with('\u{2026}'), "only the last is cut: {case}");
        }
    }
    let mut joined = shown.concat();
    if is_cut {
        assert!(joined.ends_with('\u{2026}'), "{case}");
        joined.pop();
        assert!(kept(line).starts_with(&kept(&joined)), "{case}");
    } else {
        assert_eq!(kept(&joined), kept(line), "{case}");
    }
    (shown, is_cut)
}

#[test]
fn the_parts_line_wraps_after_a_part_and_only_its_last_line_has_an_ellipsis() {
    for width in [40.0, 60.0, 90.0, 120.0, 160.0, 240.0, 400.0, 800.0] {
        let (one, one_cut) = check_wrap(LONG, &[width]);
        let (two, two_cut) = check_wrap(LONG, &[width, width]);
        let shown = |lines: &[String]| kept(&lines.concat()).chars().count();
        assert!(
            shown(&two) >= shown(&one),
            "a second line shows more: {width}"
        );
        assert!(!two_cut || one_cut, "{width}");
        if !one_cut {
            assert_eq!(two, one, "a line that fits stays on one line: {width}");
        }
    }
    // Broken after a part, the `·` at the break dropped.
    let line = "U1 TPS54331 \u{b7} L1 10uH";
    let room = mono_width("U1 TPS54331", PARTS) + 0.5;
    let broken = vec!["U1 TPS54331".to_string(), "L1 10uH".to_string()];
    assert_eq!(check_wrap(line, &[room, room]), (broken, false));
    // A word too long for a line breaks inside it; the last line is cut.
    let word = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let room = mono_width("ABCDEF", PARTS) + 0.5;
    let (shown, is_cut) = check_wrap(word, &[room, room]);
    assert!(is_cut && shown.len() == 2, "{shown:?}");
    assert!(shown[1].ends_with('\u{2026}'), "{shown:?}");
    // No room at all: nothing shows, and the line counts as cut.
    assert_eq!(wrapped(LONG, &[0.0, 0.0], PARTS), (Vec::new(), true));
    assert_eq!(wrapped(LONG, &[], PARTS), (Vec::new(), true));
}

fn look() -> CanvasLook {
    CanvasLook {
        background: Color::WHITE,
        block_fill: Color::WHITE,
        edge: Color::BLACK,
        text: Color::BLACK,
        text_secondary: Color::BLACK,
        accent: Color::BLACK,
        power: Color::BLACK,
        unlinked: Color::BLACK,
        added: Color::BLACK,
        moved: Color::BLACK,
        pending: Color::BLACK,
        text_size: TEXT,
        slop: 4.0,
        show_ground: false,
    }
}

/// A block of `shape` with a function, linked to `sheets/dcdc.snxsch`.
fn linked_block(shape: BlockShape) -> Block {
    let mut diagram = BlockDiagram::new();
    let mut ids = signex_types::object_id::SequentialIds::default();
    let at = signex_types::schematic::Point::ZERO;
    let mut fields = BlockFields::named("DC/DC Buck", at);
    fields.function = "3 A buck".into();
    fields.shape = shape;
    let id = diagram.add_block(&mut ids, fields).expect("adds");
    let mut block = diagram.block(id).expect("the block").clone();
    block.sheet = Some(SheetLink {
        sheet: signex_types::document_id::DocumentId::new(),
        path: "sheets/dcdc.snxsch".into(),
        state: LinkState::Linked,
    });
    block
}

fn parts_lines(text: &BlockText) -> Vec<&str> {
    (text.lines.iter().filter(|l| l.is_mono))
        .map(|l| l.text.as_str())
        .collect()
}

/// Half the outline's width at the edge of a line `size` px tall whose
/// middle is `dy` px from the box's middle.
fn half_at(shape: BlockShape, box_size: Size, dy: f32, size: f32) -> f32 {
    let edge = dy.abs() + size * 0.6;
    let (w, h) = (f64::from(box_size.width), f64::from(box_size.height));
    shape.half_width_at(w, h, f64::from(edge)) as f32
}

#[test]
fn block_text_is_left_aligned_at_the_mockup_inset() {
    // The mockup sets block text 12 px in from the outline, at 12 px body
    // text: one body em.
    assert!((INSET_EMS - 1.0).abs() < f32::EPSILON);
    let top_left = Point::new(100.0, 50.0);
    let box_size = Size::new(300.0, 160.0);
    let block = linked_block(BlockShape::Rectangle);
    let text = block_text(look(), &block, Some(LINE), top_left, box_size);
    let words: Vec<&str> = text.lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(words, ["DC/DC Buck", "3 A buck", "dcdc.snxsch", LINE]);
    assert!(!text.is_parts_cut);
    for line in &text.lines {
        assert!((line.at.x - (100.0 + TEXT)).abs() < 1e-3, "{line:?}");
    }
    for pair in text.lines.windows(2) {
        let step = pair[1].at.y - pair[0].at.y;
        assert!((step - TEXT * LINE_PITCH_EMS).abs() < 1e-3, "{pair:?}");
    }
    // Every shape: one left edge, inside the outline at every line.
    for shape in SHAPES {
        let text = block_text(look(), &linked_block(shape), Some(LINE), top_left, box_size);
        let left = text.lines[0].at.x;
        let centre = Point::new(top_left.x + 150.0, top_left.y + 80.0);
        for line in &text.lines {
            let case = format!("{shape:?}: {line:?}");
            assert!((line.at.x - left).abs() < 1e-3, "{case}");
            let half = half_at(shape, box_size, line.at.y - centre.y, line.size);
            assert!(line.at.x >= centre.x - half + TEXT - 1e-3, "{case}");
        }
    }
}

#[test]
fn the_parts_line_takes_a_second_line_only_when_the_block_is_tall_enough() {
    let pitch = TEXT * LINE_PITCH_EMS;
    // Room for the name, function, file and one parts line; and for many.
    let short = 4.0 * pitch + 1.0;
    let tall = 11.0 * pitch + 1.0;
    let top_left = Point::new(20.0, 30.0);
    for shape in SHAPES {
        let block = linked_block(shape);
        for (is_tall, height, most) in [(false, short, 1), (true, tall, PARTS_MAX_LINES)] {
            let mut kept_before = 0;
            for width in [120.0, 160.0, 200.0, 300.0, 600.0, 1200.0] {
                let box_size = Size::new(width, height);
                let text = block_text(look(), &block, Some(LONG), top_left, box_size);
                let parts = parts_lines(&text);
                let case = format!("{shape:?} {width} x {height}: {parts:?}");
                assert!(parts.len() <= most, "{case}");
                let last_cut = parts.last().is_none_or(|l| l.ends_with('\u{2026}'));
                assert_eq!(text.is_parts_cut, last_cut, "{case}");
                let middle = top_left.y + height / 2.0;
                let centre_x = top_left.x + width / 2.0;
                let mono = text.lines.iter().filter(|l| l.is_mono);
                for (i, line) in mono.enumerate() {
                    if i + 1 < parts.len() {
                        assert!(!line.text.ends_with('\u{2026}'), "{case}");
                    }
                    // Inside the inset on the right of the outline.
                    let half = half_at(shape, box_size, line.at.y - middle, line.size);
                    let right = line.at.x + mono_width(&line.text, line.size);
                    assert!(right <= centre_x + half - TEXT + 1e-3, "{case}");
                }
                if shape != BlockShape::Rectangle {
                    continue;
                }
                // A rectangle: a wider block shows no less of the line.
                let shown = kept(&parts.concat()).chars().count();
                assert!(shown >= kept_before, "{case}");
                kept_before = shown;
                if width == 200.0 {
                    let lines = if is_tall { 2 } else { 1 };
                    assert_eq!(parts.len(), lines, "wraps only when tall: {case}");
                    assert!(text.is_parts_cut, "{case}");
                }
                if width == 1200.0 {
                    assert_eq!(parts, [LONG], "fits whole on one line: {case}");
                    assert!(!text.is_parts_cut, "{case}");
                }
            }
        }
    }
}
