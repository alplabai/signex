// Ported from bit-field (github.com/wavedrom/bitfield @ 8f5fd3ef86: lib/render.js, getLegendItems, getLabelMask, compactLabels).
// Copyright (c) 2015-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! The colour legend above the diagram, and the single row of bit numbers
//! a compact diagram draws on top. Unlike upstream's fixed 60-unit pitch,
//! legend items are laid out by measured name width and wrap onto more
//! rows when the next one would pass the cage width.

use super::ink::{Anchor, Pen};
use super::{Geometry, Placed, fill};
use crate::skin::translate;
use crate::source::reg::js_round;
use crate::source::text::js_number;
use crate::svg::Element;
use crate::theme::{Font, Theme};

/// The legend square's side, the gap after it and the gap between items.
const SQUARE: f64 = 12.0;
const SQUARE_GAP: f64 = 6.0;
const ITEM_GAP: f64 = 18.0;

/// One legend row's height.
fn row_pitch(fontsize: f64) -> f64 {
    SQUARE.max(fontsize) + 4.0
}

/// Where one item goes: the square's left edge and its row.
struct Item {
    x: f64,
    row: usize,
}

/// Packs the items into rows no wider than `width` (an item wider than
/// that gets a row of its own), each row centred.
fn layout(entries: &[(String, Option<f64>)], width: f64, font: &Font, fontsize: f64) -> Vec<Item> {
    let mut rows: Vec<Vec<f64>> = Vec::new();
    for (name, _) in entries {
        let item = SQUARE + SQUARE_GAP + font.width(name, fontsize);
        match rows.last_mut() {
            Some(row) if row_width(row.as_slice()) + ITEM_GAP + item <= width => row.push(item),
            _ => rows.push(vec![item]),
        }
    }
    let mut items = Vec::with_capacity(entries.len());
    for (row, widths) in rows.iter().enumerate() {
        let mut x = ((width - row_width(widths)) / 2.0).max(0.0);
        for item in widths {
            items.push(Item { x, row });
            x += item + ITEM_GAP;
        }
    }
    items
}

fn row_width(widths: &[f64]) -> f64 {
    let gaps = widths.len().saturating_sub(1) as f64 * ITEM_GAP;
    widths.iter().sum::<f64>() + gaps
}

/// The legend's height: its rows, 0 for an empty legend.
pub(super) fn height(
    entries: &[(String, Option<f64>)],
    width: f64,
    font: &Font,
    fontsize: f64,
) -> f64 {
    let rows = layout(entries, width, font, fontsize)
        .last()
        .map_or(0, |item| item.row + 1);
    rows as f64 * row_pitch(fontsize)
}

/// One square in the field's fill and the name after it, per entry, in
/// rows above the lanes.
pub(super) fn legend(
    entries: &[(String, Option<f64>)],
    geometry: &Geometry,
    theme: &Theme,
    pen: &mut Pen<'_>,
) -> Element {
    let fontsize = geometry.fontsize;
    let pitch = row_pitch(fontsize);
    let top = -geometry.legend_height;
    let mut items = Element::new("g").attr("transform", translate(geometry.left, top));
    let mut pen = pen.moved(geometry.left);
    let placed = layout(entries, geometry.width, &theme.font, fontsize);
    for ((name, kind), item) in entries.iter().zip(placed) {
        let centre = (item.row as f64 + 0.5) * pitch;
        items.push(
            Element::new("rect")
                .num("x", js_round(item.x))
                .num("y", js_round(centre - SQUARE / 2.0))
                .num("width", SQUARE)
                .num("height", SQUARE)
                .paint("fill", fill(*kind, theme))
                .paint("stroke", theme.foreground)
                .num("stroke-width", 1.2 * theme.stroke_width),
        );
        // The text baseline sits 6 below its y (upstream's text offset);
        // 0.35 em under the row centre puts the name's middle on it.
        let at = (item.x + SQUARE + SQUARE_GAP, centre + 0.35 * fontsize - 6.0);
        items.push(pen.text(name, at, None, Anchor::Start));
    }
    items
}

/// Which lane-local bit positions start or end a field.
fn label_mask(fields: &[Placed<'_>], lane_bits: usize) -> Vec<bool> {
    let mut mask = vec![false; lane_bits];
    let mut bit = 0usize;
    for placed in fields {
        if let Some(slot) = mask.get_mut(bit % lane_bits) {
            *slot = true;
        }
        bit += placed.field.bits;
        if let Some(slot) = mask.get_mut((bit - 1) % lane_bits) {
            *slot = true;
        }
    }
    mask
}

/// Compact diagrams number the field borders once, above the top lane.
pub(super) fn compact_labels(
    fields: &[Placed<'_>],
    geometry: &Geometry,
    pen: &mut Pen<'_>,
) -> Element {
    let lane_bits = geometry.lane_bits;
    let y = if geometry.has_legend { 0.0 } else { -3.0 };
    let mask = label_mask(fields, lane_bits);
    let mut labels = Element::new("g").attr("transform", translate(geometry.left, y));
    let mut pen = pen.moved(geometry.left);
    for i in 0..lane_bits {
        let bit = if geometry.vflip { i } else { lane_bits - i - 1 };
        if mask.get(bit).copied().unwrap_or(false) {
            let body = js_number(bit as f64 + geometry.offset);
            let x = geometry.step * (i as f64 + 0.5);
            let y = 0.5 * geometry.fontsize + 4.0;
            labels.push(pen.text(&body, (x, y), None, Anchor::Middle));
        }
    }
    labels
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{Position, Span};
    use crate::source::reg::RegField;

    #[test]
    fn the_mask_marks_both_ends_of_each_field() {
        let field = |bits| RegField {
            bits,
            name: None,
            attrs: Vec::new(),
            kind: None,
            rotate: None,
            span: Span::at(Position::START),
        };
        let fields = [field(3), field(5)];
        let placed: Vec<Placed<'_>> = fields
            .iter()
            .map(|field| Placed {
                field,
                lsb: 0,
                msb: 0,
                lsbm: 0,
                msbm: 0,
            })
            .collect();
        let mask = label_mask(&placed, 8);
        assert_eq!(
            mask,
            vec![true, false, true, true, false, false, false, true]
        );
    }

    #[test]
    fn legend_items_wrap_by_measured_width() {
        let font = Font::dejavu_sans_mono();
        let entries: Vec<(String, Option<f64>)> = ["Command", "Argument", "Check"]
            .iter()
            .map(|name| (name.to_string(), Some(2.0)))
            .collect();
        // At 10 px the items are 60.1, 66.2 and 48.1 wide: two fit in 150.
        let items = layout(&entries, 150.0, &font, 10.0);
        let rows: Vec<usize> = items.iter().map(|item| item.row).collect();
        assert_eq!(rows, vec![0, 0, 1]);
        let first_end = items[0].x + SQUARE + SQUARE_GAP + font.width("Command", 10.0);
        assert!((items[1].x - first_end - ITEM_GAP).abs() < 1e-9);
        assert_eq!(height(&entries, 150.0, &font, 10.0), 2.0 * 16.0);
        assert_eq!(height(&[], 150.0, &font, 10.0), 0.0);
    }
}
