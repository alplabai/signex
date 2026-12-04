// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-piece-wise.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! Piece-wise analog lanes: the path's x counts cycles of the lane (one
//! unit is one cycle), its y counts brick heights upwards from the low
//! rail. A path wholly outside the wave area is left out; one that
//! straddles it is cut by the waves clip (`render::mod`).

use crate::document::Document;
use crate::layout::Layout;
use crate::path_data::scaled;
use crate::skin::translate;
use crate::svg::Element;
use crate::theme::Theme;

/// One path per piece-wise lane that shows, or `None` when none does.
pub(super) fn piece_wise(document: &Document, layout: &Layout, theme: &Theme) -> Option<Element> {
    let mut group = Element::new("g");
    for (index, lane) in document.source.lanes.iter().enumerate() {
        let Some(tokens) = &lane.piece_wise else {
            continue;
        };
        let shows = layout
            .path_box(lane, index)
            .is_some_and(|b| layout.in_waves(b.min_x, b.max_x));
        if !shows {
            continue;
        }
        let at = layout.path_placement(lane, index);
        group.push(
            Element::new("g")
                .attr("transform", translate(at.shift, at.low_rail))
                .child(
                    Element::new("path")
                        .attr("d", scaled(tokens, at.sx, -layout.ys))
                        .attr("fill", "none")
                        .paint("stroke", theme.foreground)
                        .num("stroke-width", theme.stroke_width),
                ),
        );
    }
    (!group.is_empty()).then_some(group)
}
