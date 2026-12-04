// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-wave-lane.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! One group per lane: its name, its bricks and its data labels.

use super::Ids;
use crate::document::Document;
use crate::layout::Layout;
use crate::skin::translate;
use crate::svg::Element;
use crate::theme::Theme;
use crate::wave::{LaneBricks, data_markers};

/// The lane groups, top to bottom.
pub(super) fn lanes(
    document: &Document,
    layout: &Layout,
    theme: &Theme,
    ids: &Ids,
) -> Vec<Element> {
    document
        .source
        .lanes
        .iter()
        .zip(&document.lanes)
        .enumerate()
        .map(|(index, (lane, bricks))| {
            let mut group = Element::new("g").attr(
                "transform",
                translate(0.0, layout.y0 + index as f64 * layout.yo),
            );
            if let Some(name) = lane.name.as_deref().filter(|name| !name.is_empty()) {
                group.push(text(name, layout.name_x, layout.ym, theme).attr("text-anchor", "end"));
            }
            group.push(waves(bricks, layout, theme, ids));
            group
        })
        .collect()
}

pub(super) fn text(content: &str, x: f64, y: f64, theme: &Theme) -> Element {
    Element::new("text")
        .num("x", x)
        .num("y", y)
        .paint("fill", theme.foreground)
        .attr("xml:space", "preserve")
        .text(content)
}

/// The bricks, shifted by the phase remainder, and their data labels.
fn waves(lane: &LaneBricks, layout: &Layout, theme: &Theme, ids: &Ids) -> Element {
    let mut group = Element::new("g").attr("transform", translate(lane.x_offset * layout.xs, 0.0));
    for (index, brick) in lane.bricks.iter().enumerate() {
        group.push(
            Element::new("use")
                .attr("xlink:href", ids.href(brick))
                .attr("transform", translate(index as f64 * layout.xs, 0.0)),
        );
    }
    if lane.data.is_empty() {
        return group;
    }
    for (marker, label) in data_markers(&lane.bricks).into_iter().zip(&lane.data) {
        // A run past the last shown brick (`hbounds`) is cut off anyway.
        if marker >= layout.xmax {
            continue;
        }
        group.push(
            text(label, marker * layout.xs + layout.xlabel, layout.ym, theme)
                .attr("text-anchor", "middle"),
        );
    }
    group
}
