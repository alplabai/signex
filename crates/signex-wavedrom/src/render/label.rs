// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-label.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! A short text on a box, for node letters and edge labels.

use super::text::{width as text_width, with_runs};
use crate::skin::translate;
use crate::source::text::RichText;
use crate::svg::Element;
use crate::theme::Theme;

/// Half of `value`, rounded down to a whole number as JavaScript's `>> 1`
/// does for a positive value.
fn half_floor(value: f64) -> f64 {
    ((value.trunc() as i64) >> 1) as f64
}

fn box_width(content: &RichText, size: f64, theme: &Theme) -> f64 {
    text_width(content, size, theme) + 2.0
}

/// How far right of its x a label's box reaches.
pub(super) fn box_right(content: &RichText, size: f64, theme: &Theme) -> f64 {
    let width = box_width(content, size, theme);
    width - half_floor(width)
}

pub(super) fn label(x: f64, y: f64, content: &RichText, size: f64, theme: &Theme) -> Element {
    let width = box_width(content, size, theme);
    let text = Element::new("text")
        .attr("text-anchor", "middle")
        .num("y", (0.3 * size).round())
        .num("font-size", size)
        .paint("fill", theme.node_label)
        .attr("xml:space", "preserve");
    let text = with_runs(text, content, size, theme);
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
