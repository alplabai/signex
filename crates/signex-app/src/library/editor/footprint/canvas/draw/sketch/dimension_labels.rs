//! Values on the drawing (mockup row 187): each dimension shows `name · value` in a
//! small label on its dimension line, a value being edited shows the typed
//! text with a caret, and a selected pattern shows its count and spacing
//! the same way. A reference (driven) dimension shows the value it measures
//! and draws its label and line dashed in the reference ink (mockup row 188).
//! A suppressed dimension (#2687) draws the same way, its value struck
//! through.
//! Pattern glyphs, instance slots and the conflict badge draw from here
//! too, on top of the geometry, all from one layout (`canvas::glyph_layout`).

use crate::library::editor::footprint::state::FootprintContent;
use iced::widget::canvas::{self, LineDash, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};

use super::arrows::draw_arrow_head;
use super::conflict_badge::{conflict_set, draw_conflict_badge};
use super::pattern_glyphs::{draw_instance, draw_pattern_glyph};
use super::sketch_ink::SketchInk;
use crate::library::editor::footprint::canvas::FootprintCanvasState;
use crate::library::editor::footprint::canvas::glyph_layout::{
    ADVANCE_EM, GLYPH_TEXT, Glyph, GlyphFace, sketch_glyphs,
};
use crate::library::editor::footprint::state::FootprintEditorState;

/// Corner radius of a label, in text heights.
const RADIUS_EM: f32 = 0.35;
/// Border width of a label at rest and while edited, in px.
const BORDER_PX: f32 = 1.0;
const BORDER_ACTIVE_PX: f32 = 1.6;
/// Dash of a reference dimension's label border and line, in px (the
/// mockups' `3 2`).
const REFERENCE_DASH: [f32; 2] = [3.0, 2.0];
/// Width of the line a suppressed glyph is struck through with, in px.
const STRIKE_PX: f32 = 1.2;
/// Width of a dimension line, and the length of its arrowheads, in px.
const DIMENSION_LINE_PX: f32 = 1.0;
const ARROW_HEAD_PX: f32 = 5.0;

/// The colours labels draw in on the board ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LabelInk {
    /// Inside of a label, so lines under it do not show through.
    pub fill: Color,
    /// A label's border at rest.
    pub border: Color,
    /// Label text.
    pub text: Color,
    /// An edited value, a selected pattern, an active instance slot.
    pub accent: Color,
    /// A conflicting value, an unreadable edit, the conflict badge.
    pub danger: Color,
    /// Dimension lines.
    pub dimension: Color,
    /// A reference (driven) dimension's label and line.
    pub reference: Color,
    /// The parameter name of a bound dimension's label.
    pub parameter: Color,
}

impl LabelInk {
    pub(super) fn new(danger: Color) -> Self {
        let ink = SketchInk::board();
        Self {
            fill: ink.pill,
            border: ink.pill_border,
            text: ink.label,
            accent: ink.selection,
            danger,
            dimension: ink.dimension,
            reference: ink.reference,
            parameter: ink.parameter,
        }
    }
}

/// How one label is painted.
#[derive(Debug, Clone, Copy)]
pub(super) struct LabelPaint {
    pub fill: Color,
    pub border: Color,
    pub border_px: f32,
    pub text: Color,
    /// Draw the typing caret after the text.
    pub caret: bool,
}

/// A rounded label in `rect` with `text` centred in it.
pub(super) fn draw_label(
    frame: &mut canvas::Frame,
    rect: Rectangle,
    text: &str,
    paint: LabelPaint,
) {
    draw_label_with(frame, rect, text, paint, false, None);
}

/// One run of a label's text: its words, left edge and ink.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TextRun {
    pub text: String,
    pub x: f32,
    pub colour: Color,
}

/// Separator between a parameter's name and its value on a label.
const NAME_SEPARATOR: &str = " · ";

/// The three runs of a bound dimension's `name · value` label (mockup
/// row 187): the name in `inks.parameter`, the separator in the dimension
/// ink, the value in `value`. `None` when `text` has no name. Runs sit
/// left-aligned from where the centred label starts, on the same
/// per-character advance that sizes the label.
pub(super) fn name_runs(
    text: &str,
    rect: Rectangle,
    inks: &LabelInk,
    value: Color,
) -> Option<[TextRun; 3]> {
    let (name, rest) = text.split_once(NAME_SEPARATOR)?;
    let advance = GLYPH_TEXT * ADVANCE_EM;
    let start = rect.x + rect.width / 2.0 - text.chars().count() as f32 * advance / 2.0;
    let name_len = name.chars().count() as f32;
    let sep_len = NAME_SEPARATOR.chars().count() as f32;
    Some([
        TextRun {
            text: name.to_string(),
            x: start,
            colour: inks.parameter,
        },
        TextRun {
            text: NAME_SEPARATOR.to_string(),
            x: start + name_len * advance,
            colour: inks.dimension,
        },
        TextRun {
            text: rest.to_string(),
            x: start + (name_len + sep_len) * advance,
            colour: value,
        },
    ])
}

/// [`draw_label`], its border dashed when `dashed`, and its text drawn in
/// `runs` instead of one colour when it has them.
fn draw_label_with(
    frame: &mut canvas::Frame,
    rect: Rectangle,
    text: &str,
    paint: LabelPaint,
    dashed: bool,
    runs: Option<[TextRun; 3]>,
) {
    let shape = Path::rounded_rectangle(
        Point::new(rect.x, rect.y),
        Size::new(rect.width, rect.height),
        (GLYPH_TEXT * RADIUS_EM).into(),
    );
    frame.fill(&shape, paint.fill);
    let border = Stroke::default()
        .with_width(paint.border_px)
        .with_color(paint.border);
    frame.stroke(&shape, if dashed { dash(border) } else { border });
    let centre = Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    if let Some(runs) = runs {
        for run in runs {
            frame.fill_text(canvas::Text {
                content: run.text,
                position: Point::new(run.x, centre.y),
                color: run.colour,
                size: iced::Pixels(GLYPH_TEXT),
                align_x: iced::alignment::Horizontal::Left.into(),
                align_y: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }
    } else {
        frame.fill_text(canvas::Text {
            content: text.to_string(),
            position: centre,
            color: paint.text,
            size: iced::Pixels(GLYPH_TEXT),
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
    }
    if paint.caret {
        let x = rect.x + rect.width - GLYPH_TEXT * 0.45;
        let half = GLYPH_TEXT * 0.5;
        frame.stroke(
            &Path::line(
                Point::new(x, centre.y - half),
                Point::new(x, centre.y + half),
            ),
            Stroke::default()
                .with_width(BORDER_ACTIVE_PX)
                .with_color(paint.border),
        );
    }
}

/// `stroke`, dashed as a reference dimension is.
fn dash(stroke: Stroke<'static>) -> Stroke<'static> {
    Stroke {
        line_dash: LineDash {
            segments: &REFERENCE_DASH,
            offset: 0,
        },
        ..stroke
    }
}

/// How a value label is drawn: its paint, and whether its border is
/// dashed (a reference dimension).
#[derive(Debug, Clone, Copy)]
struct ValueLook {
    paint: LabelPaint,
    dashed: bool,
}

/// The look of a value label.
fn value_look(
    ink: &LabelInk,
    editing: bool,
    invalid: bool,
    conflicting: bool,
    reference: bool,
) -> ValueLook {
    let (border, border_px) = match (editing, invalid || conflicting) {
        (_, true) => (ink.danger, BORDER_ACTIVE_PX),
        (true, false) => (ink.accent, BORDER_ACTIVE_PX),
        (false, false) if reference => (ink.reference, BORDER_ACTIVE_PX),
        (false, false) => (ink.border, BORDER_PX),
    };
    let text = if conflicting && !editing {
        ink.danger
    } else if reference {
        ink.reference
    } else {
        ink.text
    };
    ValueLook {
        paint: LabelPaint {
            fill: ink.fill,
            border,
            border_px,
            text,
            caret: editing,
        },
        dashed: reference,
    }
}

/// The colour and dash of a dimension line.
pub(super) fn dimension_stroke(
    ink: &LabelInk,
    conflicting: bool,
    reference: bool,
) -> Stroke<'static> {
    let colour = if conflicting {
        ink.danger
    } else if reference {
        ink.reference
    } else {
        ink.dimension
    };
    let stroke = Stroke::default()
        .with_width(DIMENSION_LINE_PX)
        .with_color(colour);
    if reference { dash(stroke) } else { stroke }
}

/// A dimension line from `a` to `b` with an arrowhead at each end.
fn draw_dimension_line(frame: &mut canvas::Frame, (a, b): (Point, Point), stroke: Stroke<'_>) {
    if a.distance(b) < 1.0 {
        return;
    }
    frame.stroke(&Path::line(a, b), stroke);
    let solid = Stroke {
        line_dash: LineDash::default(),
        ..stroke
    };
    draw_arrow_head(frame, a, b, ARROW_HEAD_PX, solid);
    draw_arrow_head(frame, b, a, ARROW_HEAD_PX, solid);
}

/// A value glyph: its dimension line, if it has one, and its pill.
pub(super) fn draw_value(
    frame: &mut canvas::Frame,
    glyph: &Glyph,
    ink: &LabelInk,
    conflicting: bool,
) {
    let GlyphFace::Value {
        text,
        editing,
        invalid,
        reference,
        suppressed,
        span,
    } = &glyph.face
    else {
        return;
    };
    // A suppressed dimension takes the reference look (Caner 2026-11-28).
    let dim_style = *reference || *suppressed;
    if let Some(span) = span {
        draw_dimension_line(frame, *span, dimension_stroke(ink, conflicting, dim_style));
    }
    let look = value_look(ink, *editing, *invalid, conflicting, dim_style);
    // Only a constraint's own label at rest has a name run; typed text and
    // pattern values draw in one ink.
    let runs = (!*editing && glyph.constraint().is_some())
        .then(|| name_runs(text, glyph.rect, ink, look.paint.text))
        .flatten();
    draw_label_with(frame, glyph.rect, text, look.paint, look.dashed, runs);
    if *suppressed {
        strike_through(frame, glyph.rect, look.paint.text);
    }
}

/// The line a suppressed glyph is struck through with (#2687): across the
/// middle of `rect`, inset from its rounded ends, in `colour`.
pub(super) fn strike_through(frame: &mut canvas::Frame, rect: Rectangle, colour: Color) {
    let y = rect.y + rect.height / 2.0;
    let inset = (rect.height * RADIUS_EM).min(rect.width / 4.0);
    frame.stroke(
        &Path::line(
            Point::new(rect.x + inset, y),
            Point::new(rect.x + rect.width - inset, y),
        ),
        Stroke::default().with_width(STRIKE_PX).with_color(colour),
    );
}

/// Draw the sketch's values, pattern glyphs, instance slots and conflict
/// badge, over everything else the sketch draws.
pub(in crate::library::editor::footprint::canvas::draw) fn draw_sketch_values(
    frame: &mut canvas::Frame,
    cstate: &FootprintCanvasState,
    sketch: &signex_sketch::SketchData,
    state: &FootprintEditorState,
    content: &FootprintContent,
    conflict_colour: Color,
) {
    let glyphs = sketch_glyphs(sketch, state, content, cstate);
    let ink = LabelInk::new(conflict_colour);
    let conflicts = conflict_set(state, content);
    for glyph in &glyphs {
        match &glyph.face {
            GlyphFace::Value { .. } => {
                let conflicting = glyph.constraint().is_some_and(|id| conflicts.contains(&id));
                draw_value(frame, glyph, &ink, conflicting);
            }
            GlyphFace::Pattern { .. } => draw_pattern_glyph(frame, glyph, &ink),
            GlyphFace::Instance { .. } => draw_instance(frame, glyph, &ink),
            GlyphFace::Mark { .. } => {}
        }
    }
    draw_conflict_badge(frame, &glyphs, &conflicts, state, &ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label_rect(text: &str) -> Rectangle {
        crate::library::editor::footprint::canvas::glyph_layout::label_rect(
            Point::new(100.0, 50.0),
            text,
        )
    }

    /// #3230 / #3014 (mockup row 187): the name of a bound dimension draws
    /// in the parameter ink, the separator in the dimension ink and the
    /// value in the label's own ink.
    #[test]
    fn a_bound_dimension_draws_its_name_in_the_parameter_ink() {
        let ink = LabelInk::new(Color::from_rgb(1.0, 0.0, 0.0));
        let text = "pitch · 0.65 mm";
        let runs = name_runs(text, label_rect(text), &ink, ink.text).expect("a name");
        assert_eq!(runs[0].text, "pitch");
        assert_eq!(runs[0].colour, ink.parameter);
        assert_eq!(runs[1].colour, ink.dimension);
        assert_eq!(runs[2].text, "0.65 mm");
        assert_eq!(runs[2].colour, ink.text);
        assert_ne!(ink.parameter, ink.text, "the name is its own ink");
        assert!(runs[0].x < runs[1].x && runs[1].x < runs[2].x);
    }

    /// A conflicting value keeps the name in the parameter ink and only
    /// the value turns to danger.
    #[test]
    fn a_conflicting_value_leaves_the_name_ink_alone() {
        let ink = LabelInk::new(Color::from_rgb(1.0, 0.0, 0.0));
        let text = "pitch · 0.65 mm";
        let runs = name_runs(text, label_rect(text), &ink, ink.danger).expect("a name");
        assert_eq!(runs[0].colour, ink.parameter);
        assert_eq!(runs[2].colour, ink.danger);
    }

    #[test]
    fn a_label_without_a_name_has_no_runs() {
        let ink = LabelInk::new(Color::from_rgb(1.0, 0.0, 0.0));
        assert!(name_runs("0.70 mm", label_rect("0.70 mm"), &ink, ink.text).is_none());
    }

    /// The sketch paints the one dark board ground in Graphite Light and
    /// Graphite Dark, so the name ink is the same on both and reads on it.
    #[test]
    fn the_parameter_ink_is_the_mockup_blue_and_reads_in_both_graphite_themes() {
        use signex_types::theme::ThemeId;
        let ground = super::super::super::graphite::board_look().bg;
        let luminance = |c: Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        for _theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let ink = LabelInk::new(Color::from_rgb(1.0, 0.0, 0.0));
            assert_eq!(ink.parameter, SketchInk::board().parameter);
            assert!((luminance(ink.parameter) - luminance(ground)).abs() > 0.3);
        }
        let c = SketchInk::board().parameter;
        let rgb = [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8);
        assert_eq!(rgb, [0xA9, 0xC2, 0xFF]);
    }

    #[test]
    fn an_edited_value_draws_in_the_accent_and_an_unreadable_one_in_danger() {
        let ink = LabelInk::new(Color::from_rgb(1.0, 0.0, 0.0));
        let paint = |editing, invalid, conflicting| {
            value_look(&ink, editing, invalid, conflicting, false).paint
        };
        assert_eq!(paint(true, false, false).border, ink.accent);
        assert!(paint(true, false, false).caret);
        assert_eq!(paint(true, true, false).border, ink.danger);
        assert_eq!(paint(false, false, true).text, ink.danger);
        assert_eq!(paint(false, false, false).border, ink.border);
    }

    #[test]
    fn a_reference_value_draws_dashed_in_the_reference_ink() {
        let ink = LabelInk::new(Color::from_rgb(1.0, 0.0, 0.0));
        assert_eq!(ink.reference, SketchInk::board().reference);
        let look = value_look(&ink, false, false, false, true);
        assert!(look.dashed);
        assert_eq!(look.paint.border, ink.reference);
        assert_eq!(look.paint.text, ink.reference);
        let line = dimension_stroke(&ink, false, true);
        assert_eq!(line.line_dash.segments, REFERENCE_DASH);

        let driving = value_look(&ink, false, false, false, false);
        assert!(!driving.dashed);
        assert_eq!(driving.paint.text, ink.text);
        assert!(
            dimension_stroke(&ink, false, false)
                .line_dash
                .segments
                .is_empty(),
            "a driving dimension's line is solid"
        );
    }

    #[test]
    fn the_board_ground_labels_take_the_mockup_pill() {
        let ink = LabelInk::new(Color::from_rgb(1.0, 0.0, 0.0));
        assert_eq!(ink.fill, SketchInk::board().pill);
        assert_eq!(ink.text, SketchInk::board().label);
        assert_eq!(ink.border, SketchInk::board().pill_border);
        assert_eq!(ink.dimension, SketchInk::board().dimension);
    }
}
