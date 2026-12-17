//! The timeline's chart: the readings over time, joined oldest to newest,
//! each with its value beside it, against the limit (dashed) and the
//! computed value, on a value axis with its values and a grid line at each,
//! and a time axis with the reading dates (mockup row 199). A failing
//! reading is drawn in the theme's error colour, a stale one in its warning
//! colour.

use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke};
use iced::{Color, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment, mouse};
use signex_notebook::IsoDate;
use signex_notebook::measurement::{Limit, Timeline, Tolerance, Verdict};
use signex_notebook::si;

use super::TS;
use crate::styles::HAIRLINE;

/// How a point is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    Normal,
    Fail,
    Stale,
}

/// The chart in fractions of its box: x from 0 (oldest) to 1 (newest), y
/// from 0 (top, the highest value) to 1 (bottom).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChartLayout {
    pub(crate) points: Vec<(f32, f32, Mark)>,
    /// Each point's value as written, without its unit and its trailing
    /// fractional zeros: `41`, `16.7`.
    pub(crate) readings: Vec<String>,
    pub(crate) limit: Option<f32>,
    pub(crate) computed: Option<f32>,
    /// The value axis: each tick's y and its value as written.
    pub(crate) values: Vec<(f32, String)>,
    /// The time axis: the x of each reading date, oldest first, one per day.
    pub(crate) dates: Vec<(f32, IsoDate)>,
}

/// About this many values fit the value axis.
const VALUE_TICKS: f64 = 3.0;

/// Round values a step apart across `low..=high`, each with its step: the
/// step is 1, 2 or 5 times a power of ten, so at most about
/// [`VALUE_TICKS`] of them fit.
fn value_ticks(low: f64, high: f64) -> Vec<(f64, f64)> {
    let span = high - low;
    if !span.is_finite() || span <= 0.0 {
        return Vec::new();
    }
    let step = si::step_125(span / VALUE_TICKS);
    let first = (low / step).ceil() as i64;
    let last = (high / step).floor() as i64;
    (first..=last).map(|k| (k as f64 * step, step)).collect()
}

/// A tick's value with as many digits as its step needs: `20`, `0.15`.
fn tick_text(value: f64, step: f64) -> String {
    if value == 0.0 {
        return si::number(0.0, 1);
    }
    let digits = value.abs().log10().floor() - step.log10().floor() + 1.0;
    si::number(value, digits.clamp(1.0, 12.0) as u32)
}

/// A reading's value as written, without trailing fractional zeros, as the
/// chart puts it by its point: `41.0` reads `41`, `16.70` reads `16.7`; a
/// value with no `.` stays as written (`100`, `1e3`).
pub(crate) fn point_value(written: &str) -> String {
    if !written.contains('.') || written.contains(['e', 'E']) {
        return written.to_string();
    }
    let trimmed = written.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// The value a limit draws its line at: the bound a reading must not pass
/// (the upper one of a range or a tolerance band).
pub(crate) fn limit_line(limit: Limit) -> f64 {
    match limit {
        Limit::Max { max } | Limit::Range { max, .. } => max,
        Limit::Min { min } => min,
        Limit::Nominal { nominal, tolerance } => {
            let band = match tolerance {
                Tolerance::Percent(percent) => nominal * percent / 100.0,
                Tolerance::Absolute(band) => band,
            };
            nominal + band.abs()
        }
    }
}

/// Lay out the dated readings of `timeline` that have a value. `None` when
/// there is none to draw.
pub(crate) fn layout(timeline: &Timeline) -> Option<ChartLayout> {
    let dated: Vec<_> = timeline
        .entries
        .iter()
        .rev()
        .filter_map(|e| Some((e.timestamp?, e.value?, e)))
        .map(|(at, value, e)| (at.minutes_since_epoch(), value, e, at.date()))
        .collect();
    let first = dated.first()?.0;
    let last = dated.last()?.0;
    let limit = timeline.limit.map(limit_line);
    let drawn = dated
        .iter()
        .map(|(_, v, _, _)| *v)
        .chain(limit)
        .chain(timeline.computed);
    let (mut low, mut high) = drawn.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    });
    // A tenth of the span above and below, so no point sits on the edge.
    let pad = ((high - low) * 0.1).max(high.abs().max(1.0) * 1e-3);
    low -= pad;
    high += pad;
    let y = |v: f64| ((high - v) / (high - low)) as f32;
    let span = (last - first) as f64;
    let x = |at: i64| {
        if span > 0.0 {
            ((at - first) as f64 / span) as f32
        } else {
            0.5
        }
    };
    let points = dated
        .iter()
        .map(|(at, value, entry, _)| {
            let mark = match (entry.verdict, entry.is_stale()) {
                (Some(Verdict::Fail), _) => Mark::Fail,
                (_, true) => Mark::Stale,
                _ => Mark::Normal,
            };
            (x(*at), y(*value), mark)
        })
        .collect();
    let readings = dated
        .iter()
        .map(|(_, _, entry, _)| point_value(&entry.value_text))
        .collect();
    let values = value_ticks(low, high)
        .into_iter()
        .map(|(value, step)| (y(value), tick_text(value, step)))
        .collect();
    let mut dates: Vec<(f32, IsoDate)> = Vec::new();
    for (at, _, _, date) in &dated {
        if dates.last().is_none_or(|(_, last)| last != date) {
            dates.push((x(*at), *date));
        }
    }
    Some(ChartLayout {
        points,
        readings,
        limit: limit.map(y),
        computed: timeline.computed.map(y),
        values,
        dates,
    })
}

/// The colours the chart draws with, from the theme's tokens.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChartInk {
    pub(crate) line: Color,
    pub(crate) point: Color,
    pub(crate) fail: Color,
    pub(crate) stale: Color,
    pub(crate) limit: Color,
    pub(crate) computed: Color,
    /// The two axes.
    pub(crate) axis: Color,
    /// The grid line at each value of the value axis.
    pub(crate) grid: Color,
    /// The axis values and dates, and the value beside each point.
    pub(crate) label: Color,
}

/// The chart as a canvas program.
pub(crate) struct TimelineChart {
    pub(crate) layout: ChartLayout,
    pub(crate) ink: ChartInk,
    /// The time axis as written: the x of each date and its text.
    pub(crate) dates: Vec<(f32, String)>,
    /// The computed line's label, `computed 16.7`, drawn at its right end.
    pub(crate) computed_label: Option<String>,
}

/// The limit line's dash, from the type scale.
const DASH: [f32; 2] = [TS.body / 3.0, TS.body / 4.0];
const POINT_RADIUS: f32 = TS.body / 4.0;
/// Room left at the sides so a point is not cut.
const INSET: f32 = TS.body / 2.0;
/// The trace is a little heavier than the limit and computed lines.
const TRACE_WIDTH: f32 = HAIRLINE * 1.5;
/// The axis values and dates.
pub(crate) const LABEL_SIZE: f32 = TS.caption;
/// The room left of the value axis for its values.
const VALUE_GUTTER: f32 = LABEL_SIZE * 3.5;
/// The room under the time axis for its dates.
const DATE_GUTTER: f32 = LABEL_SIZE * 1.6;
/// The gap between an axis and its labels.
const LABEL_GAP: f32 = LABEL_SIZE / 3.0;
/// A monospace digit's width, in label sizes, to keep dates apart.
const DIGIT_EMS: f32 = 0.62;
/// The grid lines' dash, a fine dotted rule (the mockup's `1.5 2.5`).
const GRID_DASH: [f32; 2] = [TS.body / 8.0, TS.body * 5.0 / 24.0];

/// Where the plot sits in a chart of a given size: right of the values,
/// above the dates; the axes run along its left and bottom edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Plot {
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) top: f32,
    pub(crate) bottom: f32,
}

impl Plot {
    pub(crate) fn in_chart(size: Size) -> Self {
        Self {
            left: VALUE_GUTTER,
            right: size.width - INSET,
            top: INSET,
            bottom: size.height - DATE_GUTTER,
        }
    }

    /// A point of the layout (fractions of the plot) in pixels; the inset
    /// keeps a point at either end whole.
    pub(crate) fn at(&self, x: f32, y: f32) -> Point {
        let width = (self.right - self.left - 2.0 * INSET).max(1.0);
        let height = (self.bottom - self.top - INSET).max(1.0);
        Point::new(self.left + INSET + x * width, self.top + y * height)
    }

    /// The box inside the axes.
    pub(crate) fn area(&self) -> Rectangle {
        Rectangle::new(
            Point::new(self.left, self.top),
            Size::new(self.right - self.left, self.bottom - self.top),
        )
    }
}

/// The y in pixels of each grid line: one at each value of the value axis.
pub(crate) fn grid_rows(layout: &ChartLayout, plot: &Plot) -> Vec<f32> {
    layout
        .values
        .iter()
        .map(|(y, _)| plot.at(0.0, *y).y)
        .collect()
}

/// Where each point's value goes, as the point's index and the box its
/// text takes, for `points` (in pixels, oldest first) labelled at `size`
/// inside `area`. A value sits above and right of its point as the mockup
/// draws it; when that spot leaves the area or covers a label already
/// placed, it takes the first clear one of above-left, below-right and
/// below-left. The newest value is placed first, so it always shows (at
/// its first spot moved into the area when none is clear); any other with
/// no clear spot is left out. Every value also keeps clear of the boxes in
/// `taken` (the computed line's label).
pub(crate) fn point_labels(
    points: &[(Point, &str)],
    area: Rectangle,
    size: f32,
    taken: &[Rectangle],
) -> Vec<(usize, Rectangle)> {
    let inside = |b: &Rectangle| {
        b.x >= area.x
            && b.y >= area.y
            && b.x + b.width <= area.x + area.width
            && b.y + b.height <= area.y + area.height
    };
    let apart = |a: &Rectangle, b: &Rectangle| {
        a.x + a.width <= b.x
            || b.x + b.width <= a.x
            || a.y + a.height <= b.y
            || b.y + b.height <= a.y
    };
    let mut placed: Vec<(usize, Rectangle)> = Vec::new();
    let newest = points.len().checked_sub(1);
    let order = newest.into_iter().chain(0..points.len().saturating_sub(1));
    for i in order {
        let (point, text) = points[i];
        let spots = label_spots(point, label_width(text, size), size);
        let clear = spots.iter().find(|b| {
            inside(b)
                && placed.iter().all(|(_, p)| apart(b, p))
                && taken.iter().all(|t| apart(b, t))
        });
        match (clear, Some(i) == newest) {
            (Some(spot), _) => placed.push((i, *spot)),
            (None, true) => placed.push((i, moved_into(spots[0], area))),
            (None, false) => {}
        }
    }
    placed.sort_by_key(|(i, _)| *i);
    placed
}

/// The box of the computed line's label `text`, at the right end of the
/// line at `line_y` (mockup row 199, moved there by the 2026-12-17
/// ruling). The first spot inside `area` that clears every box of `dots`
/// (oldest first, as [`dot_box`] gives them): under the line, over it,
/// then under and over it ending left of the newest dot. When none is
/// clear, under the line (over it when under leaves the area).
pub(crate) fn computed_label_box(
    line_y: f32,
    text: &str,
    area: Rectangle,
    size: f32,
    dots: &[Rectangle],
) -> Rectangle {
    let size = Size::new(label_width(text, size), size);
    let right_end = (area.x + area.width - LABEL_GAP - size.width).max(area.x);
    let under = line_y + LABEL_GAP;
    let over = line_y - LABEL_GAP - size.height;
    let mut spots = vec![(right_end, under), (right_end, over)];
    if let Some(newest) = dots.last() {
        let left_of = newest.x - LABEL_GAP - size.width;
        spots.extend([(left_of, under), (left_of, over)]);
    }
    let boxes: Vec<Rectangle> = spots
        .into_iter()
        .map(|(x, y)| Rectangle::new(Point::new(x, y), size))
        .collect();
    let inside = |b: &Rectangle| {
        b.x >= area.x
            && b.y >= area.y
            && b.x + b.width <= area.x + area.width
            && b.y + b.height <= area.y + area.height
    };
    let clear = |b: &Rectangle| dots.iter().all(|dot| b.intersection(dot).is_none());
    if let Some(spot) = boxes.iter().find(|b| inside(b) && clear(b)) {
        return *spot;
    }
    match boxes.iter().take(2).find(|b| inside(b)) {
        Some(spot) => *spot,
        None => moved_into(boxes[0], area),
    }
}

/// The box a point's dot takes, centred on `point`.
pub(crate) fn dot_box(point: Point) -> Rectangle {
    Rectangle::new(
        Point::new(point.x - POINT_RADIUS, point.y - POINT_RADIUS),
        Size::new(2.0 * POINT_RADIUS, 2.0 * POINT_RADIUS),
    )
}

/// `spot` moved the least way into `area`; against its left and top edges
/// when it is the larger.
fn moved_into(spot: Rectangle, area: Rectangle) -> Rectangle {
    let x = spot.x.min(area.x + area.width - spot.width).max(area.x);
    let y = spot.y.min(area.y + area.height - spot.height).max(area.y);
    Rectangle::new(Point::new(x, y), spot.size())
}

/// The four spots a value may take beside its point, in the order tried:
/// above-right, above-left, below-right, below-left.
fn label_spots(point: Point, width: f32, height: f32) -> [Rectangle; 4] {
    let size = Size::new(width, height);
    let (right, left) = (
        point.x + 2.0 * POINT_RADIUS,
        point.x - 2.0 * POINT_RADIUS - width,
    );
    let above = point.y - POINT_RADIUS / 2.0 - height;
    let below = point.y + POINT_RADIUS / 2.0;
    [(right, above), (left, above), (right, below), (left, below)]
        .map(|(x, y)| Rectangle::new(Point::new(x, y), size))
}

/// The dates of `dates` (x in pixels, text) that fit side by side, oldest
/// first: a date that would run into the last one kept is left out, but
/// the newest is always shown, in place of the one before it if need be.
pub(crate) fn spaced_dates(dates: &[(f32, String)], size: f32) -> Vec<usize> {
    let width = |i: usize| label_width(&dates[i].1, size);
    let apart = |a: usize, b: usize| dates[b].0 - dates[a].0 >= (width(a) + width(b)) / 2.0 + size;
    let mut kept: Vec<usize> = Vec::new();
    for i in 0..dates.len() {
        if kept.last().is_none_or(|&last| apart(last, i)) {
            kept.push(i);
        }
    }
    let newest = dates.len().saturating_sub(1);
    if !dates.is_empty() && kept.last() != Some(&newest) {
        // The newest date always shows: drop the kept dates it crowds.
        while kept.last().is_some_and(|&last| !apart(last, newest)) {
            kept.pop();
        }
        kept.push(newest);
    }
    kept
}

/// About how wide `text` draws at `size`; the catalog's bidi isolation
/// marks around an argument take no room.
fn label_width(text: &str, size: f32) -> f32 {
    let shown = text
        .chars()
        .filter(|c| !('\u{2066}'..='\u{2069}').contains(c))
        .count();
    shown as f32 * size * DIGIT_EMS
}

impl<M> canvas::Program<M> for TimelineChart {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let plot = Plot::in_chart(bounds.size());
        let Plot {
            left,
            right,
            top,
            bottom,
        } = plot;
        let at = |x: f32, y: f32| plot.at(x, y);
        let across_at = |y: f32| Path::line(Point::new(left, y), Point::new(right, y));
        let across = |y: f32| across_at(at(0.0, y).y);
        let grid = Stroke {
            line_dash: LineDash {
                segments: &GRID_DASH,
                offset: 0,
            },
            ..Stroke::default()
                .with_width(HAIRLINE)
                .with_color(self.ink.grid)
        };
        for y in grid_rows(&self.layout, &plot) {
            frame.stroke(&across_at(y), grid);
        }
        let axes = Path::new(|path| {
            path.move_to(Point::new(left, top));
            path.line_to(Point::new(left, bottom));
            path.line_to(Point::new(right, bottom));
        });
        frame.stroke(
            &axes,
            Stroke::default()
                .with_width(HAIRLINE)
                .with_color(self.ink.axis),
        );
        self.draw_labels(&mut frame, &plot);
        if let Some(y) = self.layout.limit {
            frame.stroke(
                &across(y),
                Stroke {
                    line_dash: LineDash {
                        segments: &DASH,
                        offset: 0,
                    },
                    ..Stroke::default()
                        .with_width(HAIRLINE)
                        .with_color(self.ink.limit)
                },
            );
        }
        if let Some(y) = self.layout.computed {
            let stroke = Stroke::default()
                .with_width(HAIRLINE)
                .with_color(self.ink.computed);
            frame.stroke(&across(y), stroke);
        }
        let trace = Path::new(|path| {
            for (i, (x, y, _)) in self.layout.points.iter().enumerate() {
                if i == 0 {
                    path.move_to(at(*x, *y));
                } else {
                    path.line_to(at(*x, *y));
                }
            }
        });
        let stroke = Stroke::default()
            .with_width(TRACE_WIDTH)
            .with_color(self.ink.line);
        frame.stroke(&trace, stroke);
        for (x, y, mark) in &self.layout.points {
            let colour = match mark {
                Mark::Normal => self.ink.point,
                Mark::Fail => self.ink.fail,
                Mark::Stale => self.ink.stale,
            };
            frame.fill(&Path::circle(at(*x, *y), POINT_RADIUS), colour);
        }
        self.draw_point_values(&mut frame, &plot);
        vec![frame.into_geometry()]
    }
}

/// A label of the chart in the axis labels' face and ink.
fn label_text(
    content: String,
    position: Point,
    (x, y): (alignment::Horizontal, alignment::Vertical),
    color: Color,
) -> canvas::Text {
    canvas::Text {
        content,
        position,
        color,
        size: Pixels(LABEL_SIZE),
        font: signex_widgets::ui_font::mono(),
        align_x: x.into(),
        align_y: y,
        ..canvas::Text::default()
    }
}

impl TimelineChart {
    /// The values left of the value axis and the dates under the time
    /// axis.
    fn draw_labels(&self, frame: &mut Frame, plot: &Plot) {
        use alignment::{Horizontal, Vertical};
        let ink = self.ink.label;
        for (y, value) in &self.layout.values {
            let position = Point::new(plot.left - LABEL_GAP, plot.at(0.0, *y).y);
            let align = (Horizontal::Right, Vertical::Center);
            frame.fill_text(label_text(value.clone(), position, align, ink));
        }
        let placed: Vec<(f32, String)> = self
            .dates
            .iter()
            .map(|(x, text)| (plot.at(*x, 0.0).x, text.clone()))
            .collect();
        for i in spaced_dates(&placed, LABEL_SIZE) {
            let (x, text) = placed[i].clone();
            // A date at either end stays whole inside the chart.
            let half = label_width(&text, LABEL_SIZE) / 2.0;
            let x = x.clamp(half, (frame.width() - half).max(half));
            let position = Point::new(x, plot.bottom + LABEL_GAP);
            let align = (Horizontal::Center, Vertical::Top);
            frame.fill_text(label_text(text, position, align, ink));
        }
    }

    /// The computed line's label at its right end, then each point's value
    /// beside it, where [`point_labels`] puts it clear of that label.
    fn draw_point_values(&self, frame: &mut Frame, plot: &Plot) {
        use alignment::{Horizontal, Vertical};
        let area = plot.area();
        let dots: Vec<Rectangle> = self
            .layout
            .points
            .iter()
            .map(|(x, y, _)| dot_box(plot.at(*x, *y)))
            .collect();
        let computed = self.layout.computed.zip(self.computed_label.as_deref());
        let taken: Vec<Rectangle> = computed
            .map(|(y, text)| {
                let line_y = plot.at(0.0, y).y;
                computed_label_box(line_y, text, area, LABEL_SIZE, &dots)
            })
            .into_iter()
            .collect();
        if let (Some((_, text)), Some(spot)) = (computed, taken.first()) {
            let align = (Horizontal::Left, Vertical::Top);
            let label = label_text(text.to_string(), spot.position(), align, self.ink.computed);
            frame.fill_text(label);
        }
        let points: Vec<(Point, &str)> = self
            .layout
            .points
            .iter()
            .zip(&self.layout.readings)
            .map(|((x, y, _), text)| (plot.at(*x, *y), text.as_str()))
            .collect();
        for (i, spot) in point_labels(&points, area, LABEL_SIZE, &taken) {
            let text = points[i].1.to_string();
            let align = (Horizontal::Left, Vertical::Top);
            frame.fill_text(label_text(text, spot.position(), align, self.ink.label));
        }
    }
}
