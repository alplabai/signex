//! Measure on the board (mockup row 193c): each result as a labelled
//! dimension, the selected one in the accent, the half-made one with its
//! live readout. Drawn over the cached board picture in the file frame, so
//! Flip and zoom keep every result where it is on the board.

use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{Color, Pixels, Point, Size, alignment};
use pcb_geom::PointNm;

use super::facts::Notes;
use super::state::{Anchor, Measurement, Pending};
use crate::app::gerber_viewer::canvas::{BoardFit, shape_path};
use crate::app::gerber_viewer::view::board_overlay::{CARD, mono};
use crate::app::gerber_viewer::{ObjectRef, OpenPackage};

/// A mono glyph's advance, in ems: how wide a label's box is.
const MONO_ADVANCE: f32 = 0.6;

/// What the dimensions are drawn with, in pixels and colours.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    /// Results not selected.
    pub ink: Color,
    /// The selected result and the one being made.
    pub accent: Color,
    pub line: f32,
    pub text: f32,
    /// The radius of an end's marker.
    pub tick: f32,
}

/// The results, then the measurement half made.
pub(in crate::app::gerber_viewer) fn paint(
    frame: &mut Frame,
    fit: &BoardFit,
    open: &OpenPackage,
    notes: &Notes,
    style: Style,
) {
    let measure = &open.measure;
    for (place, item) in measure.items.iter().enumerate() {
        let colour = if measure.selected == Some(place) {
            style.accent
        } else {
            style.ink
        };
        draw_item(frame, fit, open, item, colour, style);
        if let Some(label) = notes.pinned.get(place) {
            draw_label(frame, fit.to_screen(item.label_at()), label, colour, style);
        }
    }
    match measure.pending {
        Some(Pending::Point(from)) => draw_live(frame, fit, from, measure.cursor, notes, style),
        Some(Pending::Object(first)) => outline(frame, fit, open, first, style.accent, style),
        None => {}
    }
}

fn draw_item(
    frame: &mut Frame,
    fit: &BoardFit,
    open: &OpenPackage,
    item: &Measurement,
    colour: Color,
    style: Style,
) {
    if let Measurement::Objects {
        first,
        second,
        gap,
        centres,
    } = item
    {
        outline(frame, fit, open, *first, colour, style);
        outline(frame, fit, open, *second, colour, style);
        // With an edge gap drawn, the centre line is the quiet one.
        if let (Some(centres), Some(_)) = (centres, gap) {
            let quiet = Color {
                a: colour.a * 0.5,
                ..colour
            };
            draw_dimension(frame, fit, centres.from, centres.to, quiet, style);
        }
    }
    let (from, to) = item.ends();
    draw_dimension(frame, fit, from, to, colour, style);
}

/// A line between two file points with a marker at each end.
fn draw_dimension(
    frame: &mut Frame,
    fit: &BoardFit,
    from: PointNm,
    to: PointNm,
    colour: Color,
    style: Style,
) {
    let (a, b) = (fit.to_screen(from), fit.to_screen(to));
    let stroke = Stroke::default().with_color(colour).with_width(style.line);
    frame.stroke(&Path::line(a, b), stroke);
    for end in [a, b] {
        frame.stroke(&Path::circle(end, style.tick), stroke);
    }
}

/// The outline of one object, in `colour`.
fn outline(
    frame: &mut Frame,
    fit: &BoardFit,
    open: &OpenPackage,
    at: ObjectRef,
    colour: Color,
    style: Style,
) {
    let Some(object) = open.object(at) else {
        return;
    };
    let stroke = Stroke::default().with_color(colour).with_width(style.line);
    for shape in &object.shapes {
        frame.stroke(&shape_path(fit, shape), stroke);
    }
    if object.shapes.is_empty() {
        for point in object.anchors() {
            frame.stroke(&Path::circle(fit.to_screen(point), style.tick), stroke);
        }
    }
}

/// The first point, the line to the pointer, a ring where the pointer
/// snapped, and the live readout.
fn draw_live(
    frame: &mut Frame,
    fit: &BoardFit,
    from: Anchor,
    cursor: Option<Anchor>,
    notes: &Notes,
    style: Style,
) {
    let stroke = Stroke::default()
        .with_color(style.accent)
        .with_width(style.line);
    let start = fit.to_screen(from.at);
    frame.stroke(&Path::circle(start, style.tick), stroke);
    let Some(cursor) = cursor else {
        return;
    };
    let end = fit.to_screen(cursor.at);
    frame.stroke(&Path::line(start, end), stroke);
    if cursor.subject.is_some() {
        frame.stroke(&Path::circle(end, style.tick * 1.6), stroke);
    }
    if let Some(label) = &notes.live {
        let middle = Point::new((start.x + end.x) / 2.0, (start.y + end.y) / 2.0);
        draw_label(frame, middle, label, style.accent, style);
    }
}

/// A label centred above `at`, in a dark box edged in `colour`, so it
/// reads over any layer.
fn draw_label(frame: &mut Frame, at: Point, label: &str, colour: Color, style: Style) {
    let size = style.text;
    let centre = Point::new(at.x, at.y - size);
    let width = label.chars().count() as f32 * size * MONO_ADVANCE + size;
    let height = size * 1.5;
    let top_left = Point::new(centre.x - width / 2.0, centre.y - height / 2.0);
    let card =
        Path::new(|b| b.rounded_rectangle(top_left, Size::new(width, height), (size / 4.0).into()));
    frame.fill(&card, CARD);
    frame.stroke(
        &card,
        Stroke::default().with_color(colour).with_width(style.line),
    );
    frame.fill_text(canvas::Text {
        content: label.to_string(),
        position: centre,
        color: colour,
        size: Pixels(size),
        font: mono(),
        align_x: iced::advanced::text::Alignment::Center,
        align_y: alignment::Vertical::Center,
        ..canvas::Text::default()
    });
}
