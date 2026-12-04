// Ported from bit-field (github.com/wavedrom/bitfield @ 8f5fd3ef86: lib/render.js, labelArr, getLabel, getAttr, trimText).
// Copyright (c) 2015-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! The fills, bit numbers, names and attribute rows of one lane. Two
//! Signex changes: a text attribute row is shortened with `…` to the width
//! of its field in the lane, and a number is drawn one binary digit in each
//! bit's own cell, so neither reaches into the next field.

use super::ink::{Anchor, Pen};
use super::{Geometry, Placed, fill};
use crate::skin::translate;
use crate::source::reg::{RegLabel, js_round};
use crate::source::text::js_number;
use crate::svg::Element;
use crate::theme::Theme;

/// Space kept free at each side of a fitted attribute row.
const FIT_PAD: f64 = 2.0;

/// The bits of a field inside one lane: register `lsb`/`msb`, lane-local
/// `lsbm`/`msbm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Part {
    lsb: usize,
    msb: usize,
    lsbm: usize,
    msbm: usize,
}

/// The part of `placed` in lane `index`; `None` when the field is not in
/// the lane.
fn lane_part(placed: &Placed<'_>, lane_bits: usize, index: usize) -> Option<Part> {
    let first = placed.lsb / lane_bits;
    let last = placed.msb / lane_bits;
    if index < first || index > last {
        return None;
    }
    let (lsb, lsbm) = if index == first {
        (placed.lsb, placed.lsbm)
    } else {
        (index * lane_bits, 0)
    };
    let (msb, msbm) = if index == last {
        (placed.msb, placed.msbm)
    } else {
        ((index + 1) * lane_bits - 1, lane_bits - 1)
    };
    Some(Part {
        lsb,
        msb,
        lsbm,
        msbm,
    })
}

/// The cell column of lane-local bit position `m` (fractional for a
/// centre): bit 0 is the rightmost column unless `vflip`.
fn column(geometry: &Geometry, m: f64) -> f64 {
    if geometry.vflip {
        m
    } else {
        geometry.lane_bits as f64 - m - 1.0
    }
}

/// Labels of lane `index`; `pen` is at the lane's origin.
pub(super) fn labels(
    fields: &[Placed<'_>],
    geometry: &Geometry,
    theme: &Theme,
    index: usize,
    pen: &mut Pen<'_>,
) -> Element {
    let (step, height, fontsize) = (geometry.step, geometry.height, geometry.fontsize);
    let half_step = js_round(step / 2.0);
    let row = |y: f64| Element::new("g").attr("transform", translate(half_step, js_round(y)));
    let mut pen = pen.moved(half_step);
    let mut blanks = Element::new("g");
    let mut bits = row(-js_round(0.5 * fontsize + 4.0));
    let mut names = row(0.5 * height + 0.4 * fontsize - 6.0);
    let mut attrs = row(height + 0.7 * fontsize - 2.0);
    for placed in fields {
        let Some(part) = lane_part(placed, geometry.lane_bits, index) else {
            continue;
        };
        let field = placed.field;
        if !geometry.compact {
            let mut number = |bit: usize, m: usize| {
                let x = step * column(geometry, m as f64);
                let body = js_number(bit as f64 + geometry.offset);
                pen.text(&body, (x, 0.0), None, Anchor::Middle)
            };
            bits.push(number(part.lsb, part.lsbm));
            if part.lsbm != part.msbm {
                bits.push(number(part.msb, part.msbm));
            }
        }
        if let Some(name) = &field.name {
            let name = match (name, geometry.trim) {
                (RegLabel::Text(body), Some(char_width)) => {
                    RegLabel::Text(trim_text(body, step * field.bits as f64, char_width))
                }
                _ => name.clone(),
            };
            let y = 0.0;
            let cell = Cell { placed, part, y };
            if let Some(drawn) = label(&mut pen, geometry, &name, cell, field.rotate, None) {
                names.push(drawn);
            }
        }
        let shaded = field.name.is_none() || field.kind.is_some();
        if shaded && !(geometry.compact && field.kind.is_none()) {
            let first = if geometry.vflip { part.lsbm } else { part.msbm };
            blanks.push(
                Element::new("rect")
                    .num("x", js_round(step * column(geometry, first as f64)))
                    .num("width", js_round(step * part_cells(part)))
                    .num("height", js_round(height))
                    .attr("stroke", "none")
                    .paint("fill", fill(field.kind, theme)),
            );
        }
        if !field.attrs.is_empty() {
            attrs.push(attribute_rows(&mut pen, geometry, placed, part));
        }
    }
    Element::new("g").children([blanks, bits, names, attrs])
}

fn part_cells(part: Part) -> f64 {
    (part.msbm - part.lsbm + 1) as f64
}

/// Where a label goes: its field, the field's part in this lane, its row.
#[derive(Clone, Copy)]
struct Cell<'p, 'a> {
    placed: &'p Placed<'a>,
    part: Part,
    y: f64,
}

/// A field's attribute rows, one font size apart; `null` rows stay empty.
/// Text rows are fitted to the part's width.
fn attribute_rows(
    pen: &mut Pen<'_>,
    geometry: &Geometry,
    placed: &Placed<'_>,
    part: Part,
) -> Element {
    let space = geometry.step * part_cells(part) - 2.0 * FIT_PAD;
    let mut rows = Element::new("g");
    for (row, attr) in placed.field.attrs.iter().enumerate() {
        let Some(attr) = attr else { continue };
        let y = geometry.fontsize * row as f64;
        let cell = Cell { placed, part, y };
        if let Some(drawn) = label(pen, geometry, attr, cell, None, Some(space)) {
            rows.push(drawn);
        }
    }
    rows
}

/// A label: text centred over the part (shortened to `fit` when given),
/// or a number, one binary digit in each bit's cell. `None` when the text
/// is fitted away entirely.
fn label(
    pen: &mut Pen<'_>,
    geometry: &Geometry,
    value: &RegLabel,
    cell: Cell<'_, '_>,
    rotate: Option<f64>,
    fit: Option<f64>,
) -> Option<Element> {
    let Cell { placed, part, y } = cell;
    match value {
        RegLabel::Text(body) => {
            let body = match fit {
                Some(space) => pen.fit(body, space)?,
                None => body.clone(),
            };
            let centre = geometry.step * column(geometry, (part.msbm + part.lsbm) as f64 / 2.0);
            Some(pen.text(&body, (centre, y), rotate, Anchor::Middle))
        }
        RegLabel::Bits(value) => {
            let mut digits = Element::new("g");
            for (offset, bit_index) in (part.lsb..=part.msb).enumerate() {
                let x = geometry.step * column(geometry, (part.lsbm + offset) as f64);
                let digit = bit(*value, bit_index - placed.lsb);
                digits.push(pen.text(digit, (x, y), None, Anchor::Middle));
            }
            Some(digits)
        }
    }
}

/// Bit `i` of `value` as `"0"` or `"1"`; past bit 63 the sign repeats.
fn bit(value: i64, i: usize) -> &'static str {
    let shift = u32::try_from(i).unwrap_or(63).min(63);
    if (value >> shift) & 1 == 1 { "1" } else { "0" }
}

/// Shortens `body` with `...` to fit `space` at `char_width` per char
/// (upstream's `trim`, names only).
fn trim_text(body: &str, space: f64, char_width: f64) -> String {
    let length = body.chars().count();
    let text_width = length as f64 * char_width;
    if text_width <= space {
        return body.to_string();
    }
    let end = length as f64 - (text_width - space) / char_width - 3.0;
    let keep = if end > 0.0 { js_round(end) as usize } else { 1 };
    let mut trimmed: String = body.chars().take(keep).collect();
    trimmed.push_str("...");
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_shortens_long_names() {
        assert_eq!(trim_text("CONTROL", 100.0, 8.0), "CONTROL");
        // 12 chars × 8 = 96 > 60: keep 12 - 36/8 - 3 = 4.5 → 5 chars.
        assert_eq!(trim_text("INTERRUPT_EN", 60.0, 8.0), "INTER...");
        assert_eq!(trim_text("ABCDEFGH", 8.0, 8.0), "A...");
    }

    #[test]
    fn bits_past_63_repeat_the_sign() {
        assert_eq!(bit(-1, 200), "1");
        assert_eq!(bit(5, 200), "0");
        assert_eq!(bit(0x37, 4), "1");
    }

    #[test]
    fn lsb_msb_per_lane() {
        let field = crate::source::reg::RegField {
            bits: 20,
            name: None,
            attrs: Vec::new(),
            kind: None,
            rotate: None,
            span: crate::error::Span::at(crate::error::Position::START),
        };
        // Bits 6..=25 over 8-bit lanes: lanes 0 (part), 1, 2 (whole), 3 (part).
        let placed = Placed {
            field: &field,
            lsb: 6,
            msb: 25,
            lsbm: 6,
            msbm: 1,
        };
        let part = |index| lane_part(&placed, 8, index).map(|p| [p.lsb, p.msb, p.lsbm, p.msbm]);
        assert_eq!(part(0), Some([6, 7, 6, 7]));
        assert_eq!(part(1), Some([8, 15, 0, 7]));
        assert_eq!(part(3), Some([24, 25, 0, 1]));
        assert_eq!(part(4), None);
    }
}
