// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-label.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! A short text on a box, for node letters and edge labels.

use crate::skin::translate;
use crate::svg::Element;
use crate::theme::Theme;

/// Half of `value`, rounded down to a whole number as JavaScript's `>> 1`
/// does for a positive value.
fn half_floor(value: f64) -> f64 {
    ((value.trunc() as i64) >> 1) as f64
}

pub(super) fn label(x: f64, y: f64, content: &str, size: f64, theme: &Theme) -> Element {
    let width = theme.font.width(content, size) + 2.0;
    let text = Element::new("text")
        .attr("text-anchor", "middle")
        .num("y", (0.3 * size).round())
        .num("font-size", size)
        .paint("fill", theme.node_label)
        .attr("xml:space", "preserve")
        .text(content);
    let rect = Element::new("rect")
        .num("x", -half_floor(width))
        .num("y", -half_floor(size))
        .num("width", width)
        .num("height", size)
        .paint("fill", theme.label_background)
        .attr("stroke", "none");
    Element::new("g")
        .attr("transform", translate(x, y))
        .child(rect)
        .child(text)
}
