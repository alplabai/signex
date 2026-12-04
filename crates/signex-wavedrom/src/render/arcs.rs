// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-arcs.js, lib/arc-shape.js, skins/default.js markers).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! Edges between nodes (sharp and spline connectors, arrowheads, labels)
//! and the lowercase node letters.

use std::collections::BTreeMap;

use super::Ids;
use super::label::{box_right, label};
use crate::document::Document;
use crate::layout::Layout;
use crate::resolve::Arc;
use crate::source::text::RichText;
use crate::svg::{Element, number};
use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Point {
    x: f64,
    y: f64,
}

/// The path an edge takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    Line,
    Spline(Curve),
    /// Across, then up or down.
    AcrossFirst,
    /// Up or down, then across.
    UpFirst,
    /// Across half way, up or down, across the rest.
    Step,
}

/// Where a spline bends: its control points sit at these fractions of the
/// horizontal distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Curve {
    /// `~`: 0.7 and 0.3.
    Middle,
    /// `-~`: 0.7 and 1; the label sits at three quarters.
    Late,
    /// `~-`: 0 and 0.3; the label sits at one quarter.
    Early,
}

impl Curve {
    fn controls(self) -> (f64, f64) {
        match self {
            Curve::Middle => (0.7, 0.3),
            Curve::Late => (0.7, 1.0),
            Curve::Early => (0.0, 0.3),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Ends {
    Plain,
    Arrow,
    Both,
    Tee,
}

const CURVE: Path = Path::Spline(Curve::Middle);
const LATE_CURVE: Path = Path::Spline(Curve::Late);
const EARLY_CURVE: Path = Path::Spline(Curve::Early);

/// The connectors upstream knows; anything else is drawn as a plain line
/// in the error colour.
fn connector(shape: &str) -> Option<(Path, Ends)> {
    Some(match shape {
        "-" => (Path::Line, Ends::Plain),
        "~" => (CURVE, Ends::Plain),
        "-~" => (LATE_CURVE, Ends::Plain),
        "~-" => (EARLY_CURVE, Ends::Plain),
        "-|" => (Path::AcrossFirst, Ends::Plain),
        "|-" => (Path::UpFirst, Ends::Plain),
        "-|-" => (Path::Step, Ends::Plain),
        "->" => (Path::Line, Ends::Arrow),
        "~>" => (CURVE, Ends::Arrow),
        "-~>" => (LATE_CURVE, Ends::Arrow),
        "~->" => (EARLY_CURVE, Ends::Arrow),
        "-|>" => (Path::AcrossFirst, Ends::Arrow),
        "|->" => (Path::UpFirst, Ends::Arrow),
        "-|->" => (Path::Step, Ends::Arrow),
        "<->" => (Path::Line, Ends::Both),
        "<~>" => (CURVE, Ends::Both),
        "<-~>" => (LATE_CURVE, Ends::Both),
        "<-|>" => (Path::AcrossFirst, Ends::Both),
        "<-|->" => (Path::Step, Ends::Both),
        "+" => (Path::Line, Ends::Tee),
        _ => return None,
    })
}

fn path_data(path: Path, from: Point, to: Point) -> String {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let (fx, fy) = (number(from.x), number(from.y));
    match path {
        Path::Line => format!("M {fx},{fy} {},{}", number(to.x), number(to.y)),
        Path::Spline(curve) => {
            let (c1, c2) = curve.controls();
            format!(
                "M {fx},{fy} c {},0 {},{} {},{}",
                number(c1 * dx),
                number(c2 * dx),
                number(dy),
                number(dx),
                number(dy)
            )
        }
        Path::AcrossFirst => format!("m {fx},{fy} {},0 0,{}", number(dx), number(dy)),
        Path::UpFirst => format!("m {fx},{fy} 0,{} {},0", number(dy), number(dx)),
        Path::Step => format!(
            "m {fx},{fy} {},0 0,{} {},0",
            number(dx / 2.0),
            number(dy),
            number(dx / 2.0)
        ),
    }
}

/// Where the label of an edge goes along x.
fn label_x(path: Path, from: Point, to: Point) -> f64 {
    let dx = to.x - from.x;
    match path {
        Path::Spline(Curve::Late) => from.x + dx * 0.75,
        Path::Spline(Curve::Early) => from.x + dx * 0.25,
        Path::AcrossFirst => to.x,
        Path::UpFirst => from.x,
        _ => (from.x + to.x) / 2.0,
    }
}

/// The arrowhead, arrow tail and tee markers.
pub(super) fn markers(theme: &Theme, ids: &Ids) -> Vec<Element> {
    let marker = |name: &str, view_box: &str, ref_x: f64, width: f64, height: f64| {
        Element::new("marker")
            .attr("id", ids.id(name))
            .attr("viewBox", view_box)
            .num("refX", ref_x)
            .num("refY", if name == "tee" { 3.0 } else { 0.0 })
            .num("markerWidth", width)
            .num("markerHeight", height)
            .attr("markerUnits", "strokeWidth")
            .attr("orient", "auto")
    };
    vec![
        marker("arrowhead", "0 -4 11 8", 15.0, 10.0, 7.0).child(
            Element::new("path")
                .attr("d", "M0 -4 11 0 0 4z")
                .paint("fill", theme.accent),
        ),
        marker("arrowtail", "-11 -4 11 8", -15.0, 10.0, 7.0).child(
            Element::new("path")
                .attr("d", "M0 -4 -11 0 0 4z")
                .paint("fill", theme.accent),
        ),
        marker("tee", "0 0 1 6", 0.0, 1.0, 6.0).child(
            Element::new("path")
                .attr("d", "M 0 0 L 0 6")
                .paint("stroke", theme.accent)
                .num("stroke-width", 2.0),
        ),
    ]
}

/// Node points by letter, in the order upstream keys them: digit letters
/// first in ascending order, then the rest as first placed. A letter placed
/// again moves but keeps its order.
fn node_points(document: &Document, layout: &Layout) -> Vec<(char, Point)> {
    let mut points: Vec<(char, Point)> = Vec::new();
    let mut slots: BTreeMap<char, usize> = BTreeMap::new();
    for node in &document.resolved.nodes {
        let Some(lane) = document.source.lanes.get(node.lane) else {
            continue;
        };
        let phase = lane.phase * 2.0 + layout.xmin;
        let point = Point {
            x: layout.xs * (2.0 * node.position as f64 * lane.period * layout.hscale - phase)
                + layout.xlabel,
            y: node.lane as f64 * layout.yo + layout.y0 + layout.ys * 0.5,
        };
        match slots
            .get(&node.letter)
            .and_then(|&slot| points.get_mut(slot))
        {
            Some(entry) => entry.1 = point,
            None => {
                slots.insert(node.letter, points.len());
                points.push((node.letter, point));
            }
        }
    }
    points.sort_by_key(|(letter, _)| letter.to_digit(10).unwrap_or(10));
    points
}

fn arc(edge: &Arc, from: Point, to: Point, size: f64, theme: &Theme, ids: &Ids) -> Vec<Element> {
    let known = connector(&edge.shape);
    let path = known.map_or(Path::Line, |(path, _)| path);
    let ends = known.map_or(Ends::Plain, |(_, ends)| ends);
    let colour = if known.is_some() {
        theme.accent
    } else {
        theme.error
    };
    let mut element = Element::new("path")
        .attr("d", path_data(path, from, to))
        .attr("fill", "none")
        .paint("stroke", colour)
        .num("stroke-width", theme.stroke_width);
    element = match ends {
        Ends::Plain => element,
        Ends::Arrow => element.attr("marker-end", ids.url("arrowhead")),
        Ends::Both => element
            .attr("marker-end", ids.url("arrowhead"))
            .attr("marker-start", ids.url("arrowtail")),
        Ends::Tee => element
            .attr("marker-end", ids.url("tee"))
            .attr("marker-start", ids.url("tee")),
    };
    let mut elements = vec![element];
    if !edge.label.is_empty() {
        let x = label_x(path, from, to);
        let y = (from.y + to.y) / 2.0;
        elements.push(label(x, y, &RichText::markup(&edge.label), size, theme));
    }
    elements
}

/// The edges and node letters, or `None` when there are neither.
pub(super) fn arcs(
    document: &Document,
    layout: &Layout,
    theme: &Theme,
    ids: &Ids,
) -> Option<Element> {
    let points = node_points(document, layout);
    if points.is_empty() {
        return None;
    }
    let size = label_size(document, theme);
    let by_letter: BTreeMap<char, Point> = points.iter().copied().collect();
    let find = |letter: char| by_letter.get(&letter).copied();
    let mut group = Element::new("g");
    for edge in &document.resolved.arcs {
        if let (Some(from), Some(to)) = (find(edge.from), find(edge.to)) {
            for element in arc(edge, from, to, size, theme, ids) {
                group.push(element);
            }
        }
    }
    for (letter, point) in &points {
        if !letter.is_uppercase() && point.x > 0.0 {
            let letter = RichText::unstyled(letter.to_string());
            group.push(label(point.x, point.y, &letter, size, theme));
        }
    }
    Some(group)
}

/// The size of edge labels and node letters: `config.arcFontSize`, else
/// the theme's.
pub(super) fn label_size(document: &Document, theme: &Theme) -> f64 {
    document
        .source
        .config
        .arc_font_size
        .unwrap_or(theme.font.label_size_px)
}

/// The rightmost x (waves group) any node, node letter box or edge label
/// box reaches; `None` without nodes. Edge paths stay between their nodes'
/// x and the markers sit inside the end point, so the nodes bound them.
pub(super) fn right_extent(document: &Document, layout: &Layout, theme: &Theme) -> Option<f64> {
    let points = node_points(document, layout);
    let size = label_size(document, theme);
    let letters = points.iter().map(|(letter, point)| {
        if !letter.is_uppercase() && point.x > 0.0 {
            point.x + box_right(&RichText::unstyled(letter.to_string()), size, theme)
        } else {
            point.x
        }
    });
    let by_letter: BTreeMap<char, Point> = points.iter().copied().collect();
    let labels = document.resolved.arcs.iter().filter_map(|edge| {
        let from = by_letter.get(&edge.from).copied()?;
        let to = by_letter.get(&edge.to).copied()?;
        if edge.label.is_empty() {
            return Some(from.x.max(to.x));
        }
        let path = connector(&edge.shape).map_or(Path::Line, |(path, _)| path);
        let right =
            label_x(path, from, to) + box_right(&RichText::markup(&edge.label), size, theme);
        Some(right.max(from.x).max(to.x))
    });
    letters.chain(labels).reduce(f64::max)
}
