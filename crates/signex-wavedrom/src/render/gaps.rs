// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-gaps.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! The marks of the root `gaps` string (lines and brackets across every
//! lane, on a backdrop) and the break mark drawn over each `|` in a wave.
//! A mark wholly outside the wave area is left out; one that straddles it
//! is cut by the waves clip (`render::mod`).

use super::Ids;
use crate::document::Document;
use crate::layout::Layout;
use crate::skin::translate;
use crate::source::{GapKind, GapMark, Lane};
use crate::svg::{Element, number};
use crate::theme::{Color, Theme};

/// Half the width of the break-mark shape (`skin::bricks`, "gap").
const BREAK_HALF_WIDTH: f64 = 7.0;
/// Half the widest root `gaps` mark (the double round brackets).
const MARK_HALF_WIDTH: f64 = 5.0;

/// The gap marks, and whether any uses the break-mark shape (so `<defs>`
/// needs it).
pub(super) struct Gaps {
    pub element: Option<Element>,
    pub uses_break_mark: bool,
}

/// The x of every `|` in `lane`'s wave, inside its lane group.
fn gap_xs(lane: &Lane, wave: &str, layout: &Layout) -> Vec<f64> {
    let phase = lane.phase * 2.0 + layout.xmin;
    let mut chars = wave.chars();
    let mut position = 0.0;
    let mut sub_cycle = false;
    let mut xs = Vec::new();
    while let Some(mut next) = chars.next() {
        if next == '<' {
            sub_cycle = true;
            let Some(c) = chars.next() else { break };
            next = c;
        }
        if next == '>' {
            sub_cycle = false;
            let Some(c) = chars.next() else { break };
            next = c;
        }
        position += if sub_cycle { 1.0 } else { 2.0 * lane.period };
        if next == '|' {
            let back = if sub_cycle { 0.0 } else { lane.period };
            xs.push(layout.xs * ((position - back) * layout.hscale - phase));
        }
    }
    xs
}

fn break_mark(ids: &Ids, x: f64, y: f64) -> Element {
    Element::new("use")
        .attr("xlink:href", ids.href("gap"))
        .attr("transform", translate(x, y))
}

/// The root `gaps` marks, then one group per lane with `|` breaks.
pub(super) fn gaps(document: &Document, layout: &Layout, theme: &Theme, ids: &Ids) -> Gaps {
    let mut group = Element::new("g");
    let mut uses_break_mark = false;
    // Each lane's wave length, counted once: an `s` mark asks it per lane.
    let wave_lengths: Vec<usize> = document
        .source
        .lanes
        .iter()
        .map(|lane| {
            lane.wave
                .as_ref()
                .map_or(0, |wave| wave.value.chars().count())
        })
        .collect();
    for mark in &document.source.gaps {
        let Some((element, breaks)) = gap_mark(*mark, &wave_lengths, layout, theme, ids) else {
            continue;
        };
        uses_break_mark |= breaks;
        group.push(element);
    }
    for (index, lane) in document.source.lanes.iter().enumerate() {
        let Some(wave) = &lane.wave else { continue };
        let xs: Vec<f64> = gap_xs(lane, &wave.value, layout)
            .into_iter()
            .filter(|x| layout.in_waves(x - BREAK_HALF_WIDTH, x + BREAK_HALF_WIDTH))
            .collect();
        if xs.is_empty() {
            continue;
        }
        uses_break_mark = true;
        group.push(
            Element::new("g")
                .attr(
                    "transform",
                    translate(0.0, layout.y0 + index as f64 * layout.yo),
                )
                .children(xs.into_iter().map(|x| break_mark(ids, x, 0.0))),
        );
    }
    Gaps {
        element: (!group.is_empty()).then_some(group),
        uses_break_mark,
    }
}

/// One root `gaps` mark, half a cycle into its column, and whether it
/// placed break marks; `None` when it lies wholly outside the wave area or
/// is an `s` that marks no lane. `wave_lengths` holds each lane's wave
/// length in characters.
fn gap_mark(
    mark: GapMark,
    wave_lengths: &[usize],
    layout: &Layout,
    theme: &Theme,
    ids: &Ids,
) -> Option<(Element, bool)> {
    let cycle = 2.0 * layout.hscale * layout.xs;
    let x = cycle * (mark.column as f64 + 0.5) - layout.xmin * layout.xs;
    let shows = if mark.kind == GapKind::Breaks {
        layout.in_waves(x + 2.0 - BREAK_HALF_WIDTH, x + 2.0 + BREAK_HALF_WIDTH)
    } else {
        layout.in_waves(x - MARK_HALF_WIDTH, x + MARK_HALF_WIDTH)
    };
    if !shows {
        return None;
    }
    let group = Element::new("g").attr("transform", translate(x, 0.0));
    if mark.kind == GapKind::Breaks {
        // Lanes reached, counted from the lengths (no element is made for
        // an `s` past every wave).
        if !wave_lengths.iter().any(|&length| length > mark.column) {
            return None;
        }
        let marks = wave_lengths
            .iter()
            .enumerate()
            .filter(|&(_, &length)| length > mark.column)
            .map(|(index, _)| break_mark(ids, 2.0, layout.y0 + layout.yo * index as f64));
        return Some((group.children(marks), true));
    }
    // The waves group sits half a unit down (pixel snap), so the bracket
    // stops half a unit short to end on the lanes' bottom, inside the SVG.
    Some((
        group.children(bracket(mark.kind, layout.lanes_height() - 0.5, theme)),
        false,
    ))
}

/// The backdrop and lines of a non-break mark `height` tall.
fn bracket(kind: GapKind, height: f64, theme: &Theme) -> Vec<Element> {
    let backdrop = |width: f64| {
        let surface = theme.surface;
        Element::new("rect")
            .num("x", -width / 2.0)
            .num("width", width)
            .num("height", height)
            .paint("fill", Color { a: 0xcc, ..surface })
            .attr("stroke", "none")
    };
    let line = |x: f64| {
        Element::new("line")
            .num("x1", x)
            .num("x2", x)
            .num("y2", height)
            .paint("stroke", theme.foreground)
            .num("stroke-width", theme.stroke_width)
    };
    let path = |d: String| {
        Element::new("path")
            .attr("d", d)
            .attr("fill", "none")
            .paint("stroke", theme.foreground)
            .num("stroke-width", theme.stroke_width)
    };
    let run = number(height - 9.0);
    let square = number(height - 1.0);
    match kind {
        // Breaks are placed per lane in `gap_mark`, with no backdrop.
        GapKind::Breaks => Vec::new(),
        GapKind::Blank => vec![backdrop(4.0)],
        GapKind::Line => vec![backdrop(4.0), line(0.0)],
        GapKind::Double => vec![backdrop(4.0), line(-2.0), line(2.0)],
        GapKind::Triple => vec![backdrop(6.0), line(-3.0), line(0.0), line(3.0)],
        GapKind::SquareOpen => vec![backdrop(4.0), path(format!("M 2 0 h -4 v {square} h 4"))],
        GapKind::SquareClose => vec![backdrop(4.0), path(format!("M -2 0 h 4 v {square} h -4"))],
        GapKind::RoundOpen => vec![backdrop(4.0), path(open_round(2.0, 0.0, 4.0, &run))],
        GapKind::RoundClose => vec![backdrop(4.0), path(close_round(-2.0, 0.0, 4.0, &run))],
        GapKind::RoundCloseOpen => vec![
            backdrop(8.0),
            path(close_round(-5.0, 0.0, 4.0, &run) + &open_round(5.0, 0.0, 4.0, &run)),
        ],
        GapKind::RoundOpenOpen => vec![
            backdrop(8.0),
            path(open_round(2.0, 0.0, 4.0, &run) + &open_round(5.0, 1.0, 3.0, &run)),
        ],
        GapKind::RoundCloseClose => vec![
            backdrop(8.0),
            path(close_round(-5.0, 1.0, 3.0, &run) + &close_round(-2.0, 0.0, 4.0, &run)),
        ],
    }
}

/// `(` from `(x, y)`: a quarter arc of radius `r` left and down, a straight
/// run, and a quarter arc back right.
fn open_round(x: f64, y: f64, r: f64, run: &str) -> String {
    let (x, y, r) = (number(x), number(y), number(r));
    format!("M {x} {y} a {r} {r} 0 0 0 -{r} {r} v {run} a {r} {r} 0 0 0 {r} {r}")
}

/// `)` from `(x, y)`: the mirror of `open_round`.
fn close_round(x: f64, y: f64, r: f64, run: &str) -> String {
    let (x, y, r) = (number(x), number(y), number(r));
    format!("M {x} {y} a {r} {r} 1 0 1 {r} {r} v {run} a {r} {r} 1 0 1 -{r} {r}")
}
