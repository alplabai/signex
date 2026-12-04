// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-groups.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! Group brackets left of the lanes, with their names written upwards.

use super::text::text;
use crate::document::Document;
use crate::layout::Layout;
use crate::skin::translate;
use crate::source::text::RichText;
use crate::svg::{Element, number};
use crate::theme::Theme;

/// The brackets, or `None` when there are no groups.
pub(super) fn groups(document: &Document, layout: &Layout, theme: &Theme) -> Option<Element> {
    let groups = &document.source.groups;
    if groups.is_empty() {
        return None;
    }
    let top = layout.top();
    let size = theme.font.size_px();
    let mut element = Element::new("g");
    for group in groups {
        let first = group.first as f64;
        let count = group.count as f64;
        let d = format!(
            "m {},{} c -3,0 -5,2 -5,5 l 0,{} c 0,3 2,5 5,5",
            number(group.x + 0.5),
            number(first * layout.yo + 3.5 + top),
            number(count * layout.yo - 16.0),
        );
        element.push(
            Element::new("path")
                .attr("d", d)
                .attr("fill", "none")
                .paint("stroke", theme.accent)
                .num("stroke-width", theme.stroke_width),
        );
        let Some(name) = group.name.as_deref() else {
            continue;
        };
        let y = layout.yo * (first + count / 2.0) + top;
        element.push(
            Element::new("g")
                .attr("transform", translate(group.x - 10.0, y))
                .child(
                    Element::new("g").attr("transform", "rotate(270)").child(
                        text(&RichText::unstyled(name), 0.0, 0.0, size, theme)
                            .attr("text-anchor", "middle"),
                    ),
                ),
        );
    }
    Some(element)
}
