// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-gaps.js, the per-lane gap marks).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! The break mark drawn over each `|` in a wave.

use super::Ids;
use crate::document::Document;
use crate::layout::Layout;
use crate::skin::translate;
use crate::source::Lane;
use crate::svg::Element;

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

/// One group per lane with gaps, or `None` when no wave has a `|`.
pub(super) fn gaps(document: &Document, layout: &Layout, ids: &Ids) -> Option<Element> {
    let mut group = Element::new("g");
    for (index, lane) in document.source.lanes.iter().enumerate() {
        let Some(wave) = &lane.wave else { continue };
        let xs = gap_xs(lane, &wave.value, layout);
        if xs.is_empty() {
            continue;
        }
        let uses = xs.into_iter().map(|x| {
            Element::new("use")
                .attr("xlink:href", ids.href("gap"))
                .attr("transform", translate(x, 0.0))
        });
        group.push(
            Element::new("g")
                .attr(
                    "transform",
                    translate(0.0, layout.y0 + index as f64 * layout.yo),
                )
                .children(uses),
        );
    }
    (!group.is_empty()).then_some(group)
}
