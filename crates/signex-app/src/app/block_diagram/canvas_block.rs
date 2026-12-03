//! What a block draws inside its outline on the diagram canvas (mockup row
//! 171): the outline by shape and the lines of text in it, left-aligned at
//! the mockup's inset (#3402). The parts line is drawn in the mono face, as
//! the mockup sets it; one too wide for the outline wraps onto a second
//! line when the block is tall enough, only the last line ends in an
//! ellipsis, and the whole line shows in a tip while the pointer is over
//! the block. The fit is measured on screen, so a resize or a zoom refits
//! it on the next frame.

use std::borrow::Cow;

use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{Color, Font, Point, Size, alignment};
use signex_types::block_diagram::{Block, BlockShape, LinkState};

use super::canvas::CanvasLook;

/// The parts line's size, in body-text ems.
const PARTS_EMS: f32 = 0.8;
/// Em advance of the mono face (JetBrains Mono sets every glyph 600 of 1000
/// units wide): the least a measured width is taken to be, so the line
/// never overruns before the shaper is ready.
const MONO_ADVANCE_EM: f32 = 0.6;
/// The gap block text keeps from the outline, in body-text ems: the
/// mockup's 12 px at its 12 px body text.
pub(super) const INSET_EMS: f32 = 1.0;
/// Half a line box, in ems of the line's own size (lines are 1.2 em tall).
const HALF_LINE_EMS: f32 = 0.6;
/// The pitch of the lines in a block, in body-text ems.
pub(super) const LINE_PITCH_EMS: f32 = 1.3;
/// The most lines the parts line wraps onto (mockup row 171: two).
pub(super) const PARTS_MAX_LINES: usize = 2;
const ELLIPSIS: char = '\u{2026}';
/// What a wrap drops at its break: the space and the `·` between parts.
const BREAK_SEPARATORS: [char; 2] = [' ', '\u{b7}'];

/// The face the parts line and its tip are drawn in.
fn mono_font() -> Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// Width in px of `text` drawn in the mono face at `size` px.
pub(super) fn mono_width(text: &str, size: f32) -> f32 {
    let least = text.chars().count() as f32 * MONO_ADVANCE_EM * size;
    let family = Some(crate::fonts::CHROME_MONO_FONT);
    signex_types::font::estimate_text_width_px(text, size, family).max(least)
}

/// The room in px for a line `size` px tall whose middle is `dy` px above or
/// below the middle of a `shape` outline drawn `box_size` px: the outline's
/// width at the line's top or bottom, whichever is nearer the edge, less
/// the inset at both ends for `text_size` px body text.
pub(super) fn line_room(
    shape: BlockShape,
    box_size: Size,
    dy: f32,
    size: f32,
    text_size: f32,
) -> f32 {
    let edge = dy.abs() + size * HALF_LINE_EMS;
    let (width, height) = (f64::from(box_size.width), f64::from(box_size.height));
    let half = shape.half_width_at(width, height, f64::from(edge)) as f32;
    (2.0 * (half - text_size * INSET_EMS)).max(0.0)
}

/// `line` as drawn in `room` px at `size` px: whole when it fits; else the
/// longest start of it that fits with an ellipsis after it; else nothing.
pub(super) fn fitted(line: &str, room: f32, size: f32) -> Cow<'_, str> {
    if mono_width(line, size) <= room {
        return Cow::Borrowed(line);
    }
    let cut = |kept: usize| -> String {
        let end = line.char_indices().nth(kept).map_or(line.len(), |(i, _)| i);
        format!("{}{ELLIPSIS}", line[..end].trim_end())
    };
    let fits = |kept: usize| mono_width(&cut(kept), size) <= room;
    if !fits(0) {
        return Cow::Borrowed("");
    }
    // `fits(low)` holds; the whole line with an ellipsis is wider than the
    // whole line, which does not fit.
    let (mut low, mut high) = (0, line.chars().count());
    while high - low > 1 {
        let mid = (low + high) / 2;
        if fits(mid) {
            low = mid;
        } else {
            high = mid;
        }
    }
    Cow::Owned(cut(low))
}

/// `rest` up to `end`, less the separators before the break.
fn head_of(rest: &str, end: usize) -> &str {
    rest[..end].trim_end_matches(BREAK_SEPARATORS)
}

/// The longest start of `rest` that fits in `room` px at `size` px, broken
/// after a word, or inside the first word when that alone is too long;
/// with what follows the break. `None` when no text fits before a break.
fn break_at(rest: &str, room: f32, size: f32) -> Option<(&str, &str)> {
    let fits = |end: usize| mono_width(head_of(rest, end), size) <= room;
    let after_word = (rest.match_indices(' ').map(|(i, _)| i))
        .filter(|&i| !head_of(rest, i).is_empty())
        .take_while(|&i| fits(i))
        .last();
    let end = match after_word {
        Some(end) => end,
        None => (rest.char_indices().map(|(i, _)| i).skip(1))
            .take_while(|&i| fits(i))
            .last()?,
    };
    let head = head_of(rest, end);
    let tail = rest[end..].trim_start_matches(BREAK_SEPARATORS);
    (!head.is_empty()).then_some((head, tail))
}

/// `line` wrapped onto at most `rooms.len()` lines, line `i` fitting in
/// `rooms[i]` px at `size` px, and whether any of it was left out. A line
/// breaks after a word (the space and `·` there dropped), or inside a word
/// too long for its line; only the last line is cut with an ellipsis
/// ([`fitted`]).
pub(super) fn wrapped(line: &str, rooms: &[f32], size: f32) -> (Vec<String>, bool) {
    let mut shown = Vec::new();
    let mut rest = line;
    for (i, &room) in rooms.iter().enumerate() {
        if rest.is_empty() {
            break;
        }
        let is_last = i + 1 == rooms.len();
        let broken = if is_last || mono_width(rest, size) <= room {
            None
        } else {
            break_at(rest, room, size)
        };
        let Some((head, tail)) = broken else {
            let last = fitted(rest, room, size);
            let is_cut = &*last != rest;
            if !last.is_empty() {
                shown.push(last.into_owned());
            }
            return (shown, is_cut);
        };
        shown.push(head.to_string());
        rest = tail;
    }
    (shown, !rest.is_empty())
}

/// One line of text in a block: the middle of its left end at `at`, px.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PlacedLine {
    pub(super) text: String,
    pub(super) color: Color,
    pub(super) size: f32,
    pub(super) at: Point,
    /// Drawn in the mono face: a line of the parts line.
    pub(super) is_mono: bool,
}

/// The text a block draws in its box on screen.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct BlockText {
    pub(super) lines: Vec<PlacedLine>,
    /// Whether some of the parts line was left out, so it shows whole in a
    /// tip on hover (#3402).
    pub(super) is_parts_cut: bool,
}

/// The text of `block` with its `parts` line, its box at `top_left` and
/// `box_size` px on screen: the lines of [`block_lines`], stacked about the
/// box's middle, left-aligned at one edge inset from the outline where it
/// is narrowest. The parts line takes a second line only when the box has
/// room for it and one line cannot show it whole.
pub(super) fn block_text(
    look: CanvasLook,
    block: &Block,
    parts: Option<&str>,
    top_left: Point,
    box_size: Size,
) -> BlockText {
    let pitch = look.text_size * LINE_PITCH_EMS;
    let room = (box_size.height / pitch).floor().max(0.0) as usize;
    let mut lines = block_lines(look, block, parts, room);
    // The parts line is the very slice `block_lines` was given.
    let has_parts = parts.is_some_and(|p| lines.last().is_some_and(|l| std::ptr::eq(l.0, p)));
    let parts_line = if has_parts { lines.pop() } else { None };
    let placed = |slots: usize| {
        BoxText {
            look,
            shape: block.shape,
            top_left,
            box_size,
        }
        .place(&lines, parts_line.map(|p| (p, slots)))
    };
    if parts_line.is_none() {
        return placed(0);
    }
    let most = PARTS_MAX_LINES.min(room.saturating_sub(lines.len())).max(1);
    let mut text = placed(1);
    for slots in 2..=most {
        if !text.is_parts_cut {
            break;
        }
        text = placed(slots);
    }
    text
}

/// A block's box on screen, as its text is placed in it.
struct BoxText {
    look: CanvasLook,
    shape: BlockShape,
    top_left: Point,
    box_size: Size,
}

impl BoxText {
    /// `lines`, then the parts line wrapped onto `slots` lines.
    fn place(
        &self,
        lines: &[(&str, Color, f32)],
        parts: Option<((&str, Color, f32), usize)>,
    ) -> BlockText {
        let (look, box_size) = (self.look, self.box_size);
        let pitch = look.text_size * LINE_PITCH_EMS;
        let slots = parts.map_or(0, |(_, slots)| slots);
        let middle = self.top_left.y + box_size.height / 2.0;
        let first = middle - pitch * ((lines.len() + slots) as f32 - 1.0) / 2.0;
        let y = |i: usize| first + pitch * i as f32;
        let parts_size = parts.map_or(0.0, |((_, _, size), _)| size);
        let sizes = (lines.iter().map(|l| l.2)).chain(std::iter::repeat_n(parts_size, slots));
        let rooms: Vec<f32> = (sizes.enumerate())
            .map(|(i, size)| line_room(self.shape, box_size, y(i) - middle, size, look.text_size))
            .collect();
        // One left edge for every line: the inset from the outline where
        // it is narrowest; a line's room runs from there to the inset on
        // its own right.
        let narrowest = rooms.iter().copied().reduce(f32::min).unwrap_or(0.0);
        let left = self.top_left.x + box_size.width / 2.0 - narrowest / 2.0;
        let mut placed: Vec<PlacedLine> = (lines.iter().enumerate())
            .map(|(i, &(text, color, size))| PlacedLine {
                text: text.to_string(),
                color,
                size,
                at: Point::new(left, y(i)),
                is_mono: false,
            })
            .collect();
        let Some(((line, color, size), _)) = parts else {
            return BlockText {
                lines: placed,
                is_parts_cut: false,
            };
        };
        let own: Vec<f32> = (rooms[lines.len()..].iter())
            .map(|room| (room + narrowest) / 2.0)
            .collect();
        let (shown, is_parts_cut) = wrapped(line, &own, size);
        placed.extend(shown.into_iter().enumerate().map(|(k, text)| PlacedLine {
            text,
            color,
            size,
            at: Point::new(left, y(lines.len() + k)),
            is_mono: true,
        }));
        BlockText {
            lines: placed,
            is_parts_cut,
        }
    }
}

/// Draw `text`, each line left-aligned at its point.
pub(super) fn draw_block_text(frame: &mut Frame, text: &BlockText) {
    for line in text.lines.iter().filter(|l| !l.text.is_empty()) {
        let mut drawn = canvas::Text {
            content: line.text.clone(),
            position: line.at,
            color: line.color,
            size: iced::Pixels(line.size),
            align_x: iced::advanced::text::Alignment::Left,
            align_y: alignment::Vertical::Center,
            ..canvas::Text::default()
        };
        if line.is_mono {
            drawn.font = mono_font();
        }
        frame.fill_text(drawn);
    }
}

/// The whole parts `line` of a block whose line is cut, in a pill centred
/// under `bottom`, the middle of the block's bottom edge on screen.
pub(super) fn draw_parts_tip(frame: &mut Frame, bottom: Point, line: &str, look: CanvasLook) {
    let size = look.text_size * PARTS_EMS;
    let height = look.text_size * 1.5;
    let width = mono_width(line, size) + look.text_size;
    let top_left = Point::new(bottom.x - width / 2.0, bottom.y + look.text_size * 0.4);
    let pill = Path::rectangle(top_left, Size::new(width, height));
    frame.fill(&pill, look.background);
    frame.stroke(
        &pill,
        Stroke::default().with_color(look.edge).with_width(1.0),
    );
    frame.fill_text(canvas::Text {
        content: line.to_string(),
        position: Point::new(bottom.x, top_left.y + height / 2.0),
        color: look.text,
        size: iced::Pixels(size),
        font: mono_font(),
        align_x: iced::advanced::text::Alignment::Center,
        align_y: alignment::Vertical::Center,
        ..canvas::Text::default()
    });
}

/// The lines drawn in a block, top to bottom: its name, its function, its
/// linked sheet's file and its `parts` line (#3180, mockup row 171), each
/// with its colour and size. The name and function are always drawn; the
/// sheet's lines only while they fit in `room` lines of the block's height
/// on screen, the parts line dropped first.
pub(super) fn block_lines<'s>(
    look: CanvasLook,
    block: &'s Block,
    parts: Option<&'s str>,
    room: usize,
) -> Vec<(&'s str, Color, f32)> {
    let mut lines = vec![(block.name.as_str(), look.text, look.text_size)];
    if !block.function.is_empty() {
        let size = look.text_size * 0.85;
        lines.push((block.function.as_str(), look.text_secondary, size));
    }
    let always = lines.len();
    let linked = block
        .sheet
        .as_ref()
        .filter(|l| l.state == LinkState::Linked);
    if let Some(link) = linked {
        let path = link.path.as_str();
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        lines.push((file, look.text_secondary, look.text_size * 0.8));
    }
    if let Some(parts) = parts {
        lines.push((parts, look.text_secondary, look.text_size * PARTS_EMS));
    }
    lines.truncate(room.max(always));
    lines
}

/// The outline of a block of `shape` in its box.
pub(super) fn shape_path(shape: BlockShape, top_left: Point, size: Size) -> Path {
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    match shape {
        BlockShape::Rectangle => Path::rectangle(top_left, size),
        BlockShape::RoundedRectangle => {
            let radius = (BlockShape::corner_radius(width, height) as f32).max(1.0);
            Path::new(|b| b.rounded_rectangle(top_left, size, radius.into()))
        }
        BlockShape::Ellipse => {
            let centre = Point::new(
                top_left.x + size.width / 2.0,
                top_left.y + size.height / 2.0,
            );
            Path::new(|b| {
                b.ellipse(canvas::path::arc::Elliptical {
                    center: centre,
                    radii: iced::Vector::new(size.width / 2.0, size.height / 2.0),
                    rotation: iced::Radians(0.0),
                    start_angle: iced::Radians(0.0),
                    end_angle: iced::Radians(std::f32::consts::TAU),
                });
            })
        }
        BlockShape::Hexagon => {
            let inset = BlockShape::hexagon_point_depth(width, height) as f32;
            let (x, y, w, h) = (top_left.x, top_left.y, size.width, size.height);
            Path::new(|b| {
                b.move_to(Point::new(x + inset, y));
                b.line_to(Point::new(x + w - inset, y));
                b.line_to(Point::new(x + w, y + h / 2.0));
                b.line_to(Point::new(x + w - inset, y + h));
                b.line_to(Point::new(x + inset, y + h));
                b.line_to(Point::new(x, y + h / 2.0));
                b.close();
            })
        }
    }
}
