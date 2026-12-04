//! Threshold level lines: a dashed line across the waves of a lane at the
//! level's height between the lane's rails (0 % on the low rail, 100 % on
//! the high one), labelled `TH↑n%` or `TH↓n%` right of the waves and of
//! everything the edges draw. A Signex extension; see docs/WAVEFORMS.md,
//! "Signex additions".

use super::arcs;
use crate::document::Document;
use crate::layout::Layout;
use crate::resolve::{Direction, Threshold};
use crate::svg::{Element, number};
use crate::theme::{Color, Theme};

/// Space before a label column and after the last one.
const LABEL_GAP: f64 = 4.0;
/// A label box's height, in label sizes; the box is centred on its line.
const LABEL_HEIGHT: f64 = 1.2;

/// The y of `level` percent on `lane`, inside the waves group: between the
/// high rail (`y0` from the lane top) and the low rail one brick below.
fn level_y(layout: &Layout, lane: usize, level: f64) -> f64 {
    let high_rail = layout.y0 + lane as f64 * layout.yo;
    high_rail + layout.ys * (1.0 - level / 100.0)
}

fn label_text(line: &Threshold) -> String {
    let arrow = match line.direction {
        Direction::Up => '↑',
        Direction::Down => '↓',
    };
    format!("TH{arrow}{}%", number(line.level))
}

fn style(line: &Threshold, theme: &Theme) -> (Color, &'static str) {
    match line.direction {
        Direction::Up => (theme.threshold_high, "6,3"),
        Direction::Down => (theme.threshold_low, "3,4"),
    }
}

/// One line and where its label goes, in the waves group.
#[derive(Debug, Clone, PartialEq)]
struct Placed {
    line: Threshold,
    /// The line's y; the label box is centred on it.
    y: f64,
    text: String,
    /// The label box's left edge and width.
    x: f64,
    width: f64,
}

/// Where the labels start: past the end of every lane's waves and past
/// every node, node letter and edge label.
fn labels_start(document: &Document, layout: &Layout, theme: &Theme) -> f64 {
    let waves_end = document
        .lanes
        .iter()
        .map(|lane| (lane.x_offset + (lane.bricks.len() as f64).min(layout.xmax)) * layout.xs)
        .fold(layout.xmax * layout.xs, f64::max);
    let arcs_end = arcs::right_extent(document, layout, theme).unwrap_or(f64::NEG_INFINITY);
    waves_end.max(arcs_end) + LABEL_GAP
}

/// The column of each label, labels taken top to bottom: the first column
/// where the label is at least one label box height from every label
/// already there, else a new column.
fn columns(placed: &[Placed], size: f64) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..placed.len()).collect();
    order.sort_by(|&a, &b| placed[a].y.total_cmp(&placed[b].y));
    let mut columns: Vec<Vec<usize>> = Vec::new();
    for index in order {
        let y = placed[index].y;
        let free = columns.iter().position(|members| {
            members
                .iter()
                .all(|&other| (placed[other].y - y).abs() >= LABEL_HEIGHT * size)
        });
        match free.and_then(|column| columns.get_mut(column)) {
            Some(members) => members.push(index),
            None => columns.push(vec![index]),
        }
    }
    columns
}

/// Places every label. Rule: a label stays level with its line; labels
/// that would overlap go into further columns to the right
/// ([`columns`]), each column as wide as its widest label plus
/// `LABEL_GAP`.
fn place(document: &Document, layout: &Layout, theme: &Theme) -> Vec<Placed> {
    let size = arcs::label_size(document, theme);
    let mut placed: Vec<Placed> = document
        .resolved
        .thresholds
        .iter()
        .filter(|line| line.lane < layout.lanes)
        .map(|line| {
            let text = label_text(line);
            Placed {
                line: *line,
                y: level_y(layout, line.lane, line.level),
                width: theme.font.width(&text, size),
                text,
                x: 0.0,
            }
        })
        .collect();
    let mut x = labels_start(document, layout, theme);
    for members in columns(&placed, size) {
        let mut widest: f64 = 0.0;
        for index in members {
            if let Some(label) = placed.get_mut(index) {
                label.x = x;
                widest = widest.max(label.width);
            }
        }
        x += widest + LABEL_GAP;
    }
    placed
}

/// How much wider the diagram must be so the labels fit; 0 without
/// thresholds.
pub(super) fn extra_width(document: &Document, layout: &Layout, theme: &Theme) -> f64 {
    let right = place(document, layout, theme)
        .iter()
        .map(|label| label.x + label.width)
        .reduce(f64::max);
    match right {
        // 0.5: the waves group's offset.
        Some(right) => (layout.xg + 0.5 + right + LABEL_GAP - layout.width).max(0.0),
        None => 0.0,
    }
}

/// The threshold lines and labels, or `None` when there are none. Drawn in
/// the waves group, so x 0 is the start of the waves.
pub(super) fn thresholds(document: &Document, layout: &Layout, theme: &Theme) -> Option<Element> {
    let placed = place(document, layout, theme);
    if placed.is_empty() {
        return None;
    }
    let size = arcs::label_size(document, theme);
    let end = layout.xmax * layout.xs;
    let mut group = Element::new("g");
    for label in placed {
        let (colour, dashes) = style(&label.line, theme);
        group.push(
            Element::new("line")
                .num("x1", 0.0)
                .num("y1", label.y)
                .num("x2", end)
                .num("y2", label.y)
                .paint("stroke", colour)
                .num("stroke-width", theme.stroke_width)
                .attr("stroke-dasharray", dashes),
        );
        group.push(
            Element::new("text")
                .num("x", label.x)
                .num("y", label.y + (0.3 * size).round())
                .num("font-size", size)
                .paint("fill", colour)
                .text(label.text),
        );
    }
    Some(group)
}

#[cfg(test)]
mod tests;
