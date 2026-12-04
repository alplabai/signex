// Ported from bit-field (github.com/wavedrom/bitfield @ 8f5fd3ef86: lib/render.js, lane, cage, skipField).
// Copyright (c) 2015-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! One lane: the cage of bit cells, the lane's labels (`labels.rs`) and
//! the lane labels at its sides.

use super::ink::{Anchor, Pen};
use super::labels::labels;
use super::{Geometry, Placed, lane_label, line};
use crate::skin::translate;
use crate::source::reg::{RegConfig, js_round};
use crate::svg::Element;
use crate::theme::Theme;

/// Lane `index` (0 holds bit 0).
pub(super) fn lane(
    fields: &[Placed<'_>],
    config: &RegConfig,
    geometry: &Geometry,
    theme: &Theme,
    index: usize,
    pen: &mut Pen<'_>,
) -> Element {
    let row = if geometry.hflip {
        index
    } else {
        geometry.lanes.saturating_sub(index + 1)
    };
    let pitch = if geometry.compact {
        geometry.height
    } else {
        geometry.vspace
    };
    let ty = js_round(row as f64 * pitch + geometry.top);
    let mut pen = pen.moved(geometry.left);
    let mut lane = Element::new("g")
        .attr("transform", translate(geometry.left, ty))
        .child(cage(fields, geometry, theme, index))
        .child(labels(fields, geometry, theme, index, &mut pen));
    let middle = js_round(geometry.height / 2.0);
    let sides = [
        (&config.label_left, Anchor::End, -4.0),
        (&config.label_right, Anchor::Start, geometry.width + 4.0),
    ];
    for (side, anchor, x) in sides {
        if let Some(side) = side {
            lane.push(pen.text(&lane_label(side, index), (x, middle), None, anchor));
        }
    }
    lane
}

/// A horizontal line `len` long from (`x`, `y`).
fn hline(len: f64, x: f64, y: f64) -> Element {
    line(x, y, x + len, y)
}

/// A vertical line `len` long from (`x`, `y`).
fn vline(len: f64, x: f64, y: f64) -> Element {
    line(x, y, x, y + len)
}

/// Compact mode hides the cell borders inside reserved fields.
fn skip_field(fields: &[Placed<'_>], geometry: &Geometry, bit: usize) -> bool {
    geometry.compact
        && fields
            .iter()
            .any(|p| p.field.is_reserved() && bit > p.lsb && bit <= p.msb + 1)
}

/// The outline and the cell ticks; field borders run the full height.
fn cage(fields: &[Placed<'_>], geometry: &Geometry, theme: &Theme, index: usize) -> Element {
    let (width, height) = (geometry.width, geometry.height);
    let lane_bits = geometry.lane_bits;
    let cell = width / lane_bits as f64;
    let edge_x = if geometry.vflip { width } else { 0.0 };
    let mut lines = Vec::new();
    if geometry.sparse {
        let skip_edge = geometry.uneven && geometry.bits % 2 == 1 && index + 1 == geometry.lanes;
        if skip_edge {
            let x = if geometry.vflip { 0.0 } else { cell };
            lines.push(hline(width - cell, x, 0.0));
            lines.push(hline(width - cell, x, height));
        } else if !geometry.compact {
            lines.push(hline(width, 0.0, 0.0));
            lines.push(hline(width, 0.0, height));
            lines.push(vline(height, edge_x, 0.0));
        }
    } else {
        lines.push(hline(width, 0.0, 0.0));
        lines.push(vline(height, edge_x, 0.0));
        lines.push(hline(width, 0.0, height));
    }
    // JavaScript's `height >>> 3` for the short cell ticks.
    let tick = (height.max(0.0).trunc() / 8.0).floor();
    let first = index * lane_bits;
    let cells = if geometry.sparse {
        lane_bits + 1
    } else {
        lane_bits
    };
    for k in 0..cells {
        let bit = first + k;
        let column = if geometry.vflip { k } else { lane_bits - k };
        let x = column as f64 * cell;
        if geometry.sparse {
            sparse_cell(fields, geometry, &mut lines, (k, bit, x), tick);
        } else if k == 0 || fields.iter().any(|p| p.lsb == bit) {
            lines.push(vline(height, x, 0.0));
        } else {
            lines.push(vline(tick, x, 0.0));
            lines.push(vline(-tick, x, height));
        }
    }
    Element::new("g")
        .paint("stroke", theme.foreground)
        .num("stroke-width", theme.stroke_width)
        .attr("stroke-linecap", "round")
        .children(lines)
}

/// One border of the sparse cage: only field borders and the lane ends.
fn sparse_cell(
    fields: &[Placed<'_>],
    geometry: &Geometry,
    lines: &mut Vec<Element>,
    (k, bit, x): (usize, usize, f64),
    tick: f64,
) {
    let lane_bits = geometry.lane_bits;
    let height = geometry.height;
    let shown = (!skip_field(fields, geometry, bit) && k != 0)
        || (!skip_field(fields, geometry, bit + 1) && k != lane_bits);
    if shown {
        if k == 0 || k == lane_bits || fields.iter().any(|p| p.msb + 1 == bit) {
            lines.push(vline(height, x, 0.0));
        } else {
            lines.push(vline(tick, x, 0.0));
            lines.push(vline(-tick, x, height));
        }
    }
    if geometry.compact && k != 0 && !skip_field(fields, geometry, bit) {
        let cell = geometry.width / lane_bits as f64;
        lines.push(hline(cell, x, 0.0));
        lines.push(hline(cell, x, height));
    }
}
