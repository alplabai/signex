// Ported from bit-field (github.com/wavedrom/bitfield @ 8f5fd3ef86: lib/render.js, render and optDefaults).
// Copyright (c) 2015-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! Bit-field register diagrams: one row of bit cells per lane, LSB on the
//! right unless `vflip`, the last lane on top unless `hflip`. Colours come
//! from the theme; the default font size is the theme's. Unlike upstream,
//! attribute rows are fitted to their field, the legend is laid out by
//! measured width, and the drawing widens to hold every text
//! (docs/WAVEFORMS.md, the "differs from WaveDrom on purpose" list).

mod ink;
mod labels;
mod lane;
mod legend;

use crate::document::DiagramKind;
use crate::error::Warning;
use crate::render::Rendered;
use crate::skin::translate;
use crate::source::reg::{LaneLabel, RegField, RegSource, js_round};
use crate::svg::{Element, number};
use crate::theme::{Color, Theme};
use ink::{Ink, Pen};

const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";

/// Sizes and switches, as upstream's `opt` after its defaults.
pub(super) struct Geometry {
    pub hspace: f64,
    pub vspace: f64,
    pub lanes: usize,
    /// The register width.
    pub bits: usize,
    /// Bits per lane (upstream's `mod`).
    pub lane_bits: usize,
    pub fontsize: f64,
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    /// The cage width and one lane's cage height.
    pub width: f64,
    pub height: f64,
    /// One bit cell's width.
    pub step: f64,
    pub compact: bool,
    pub hflip: bool,
    pub vflip: bool,
    pub sparse: bool,
    pub uneven: bool,
    pub trim: Option<f64>,
    pub offset: f64,
    pub has_legend: bool,
    /// The legend rows' height above the lanes (0 without a legend).
    pub legend_height: f64,
}

impl Geometry {
    fn new(source: &RegSource, theme: &Theme) -> Geometry {
        let config = &source.config;
        let fontsize = config.fontsize.unwrap_or_else(|| theme.font.size_px());
        let max_attrs = source
            .fields
            .iter()
            .map(|field| field.attrs.len())
            .max()
            .unwrap_or(0) as f64;
        let vspace = config.vspace.unwrap_or((max_attrs + 4.0) * fontsize);
        let side = |given: Option<f64>, labelled: bool| {
            given.unwrap_or(if labelled {
                js_round(0.1 * config.hspace)
            } else {
                4.0
            })
        };
        let right = side(config.margin.right, config.label_right.is_some());
        let left = side(config.margin.left, config.label_left.is_some());
        let (top, bottom) = match config.margin.top {
            None => (
                1.5 * fontsize,
                config.margin.bottom.unwrap_or(fontsize * max_attrs + 4.0),
            ),
            Some(top) => (top, config.margin.bottom.unwrap_or(4.0)),
        };
        let lane_bits = source.lane_bits();
        let width = config.hspace - left - right - 1.0;
        let legend_height = config.legend.as_ref().map_or(0.0, |entries| {
            legend::height(entries, width, &theme.font, fontsize)
        });
        Geometry {
            hspace: config.hspace,
            vspace,
            lanes: config.lanes,
            bits: source.width_bits(),
            lane_bits,
            fontsize,
            top,
            bottom,
            left,
            width,
            height: vspace - top - bottom,
            step: width / lane_bits as f64,
            compact: config.compact,
            hflip: config.hflip,
            vflip: config.vflip,
            sparse: config.sparse,
            uneven: config.uneven,
            trim: config.trim,
            offset: config.offset,
            has_legend: config.legend.is_some(),
            legend_height,
        }
    }

    /// The whole drawing's height.
    fn total_height(&self) -> f64 {
        let mut height = self.vspace * self.lanes as f64;
        if self.compact {
            height -= (self.lanes as f64 - 1.0) * (self.top + self.bottom);
        }
        height + self.legend_height
    }
}

/// A field and its bit positions: `lsb`/`msb` in the register, `lsbm`/
/// `msbm` within a lane.
pub(super) struct Placed<'a> {
    pub field: &'a RegField,
    pub lsb: usize,
    pub msb: usize,
    pub lsbm: usize,
    pub msbm: usize,
}

fn place(fields: &[RegField], lane_bits: usize) -> Vec<Placed<'_>> {
    let mut lsb = 0;
    fields
        .iter()
        .map(|field| {
            let msb = lsb + field.bits - 1;
            let placed = Placed {
                field,
                lsb,
                msb,
                lsbm: lsb % lane_bits,
                msbm: msb % lane_bits,
            };
            lsb += field.bits;
            placed
        })
        .collect()
}

/// Draws a register diagram.
pub(crate) fn render(source: &RegSource, theme: &Theme, warnings: Vec<Warning>) -> Rendered {
    let geometry = Geometry::new(source, theme);
    let placed = place(&source.fields, geometry.lane_bits);
    let height = geometry.total_height();
    let mut ink = Ink::new();
    let mut parts = Vec::new();
    {
        let mut pen = Pen::new(&theme.font, geometry.fontsize, &mut ink);
        let config = &source.config;
        for index in 0..geometry.lanes {
            let lane = lane::lane(&placed, config, &geometry, theme, index, &mut pen);
            parts.push(lane);
        }
        if geometry.compact {
            parts.push(legend::compact_labels(&placed, &geometry, &mut pen));
        }
        if let Some(entries) = &source.config.legend {
            parts.push(legend::legend(entries, &geometry, theme, &mut pen));
        }
    }
    // Text reaching past either side widens the drawing; the body moves
    // right for text left of 0.
    let shift = if ink.min < -0.5 {
        (-0.5 - ink.min).ceil()
    } else {
        0.0
    };
    let width = geometry.hspace.max((ink.max + 0.5 + shift + 1.0).ceil());
    let body = Element::new("g")
        .attr(
            "transform",
            translate(0.5 + shift, 0.5 + geometry.legend_height),
        )
        .attr("text-anchor", "middle")
        .num("font-size", geometry.fontsize)
        .attr("font-family", theme.font.family.clone())
        .attr("font-weight", source.config.fontweight.clone())
        .paint("fill", theme.foreground)
        .children(parts);
    let mut svg = Element::new("svg")
        .attr("xmlns", SVG_NAMESPACE)
        .num("width", width)
        .num("height", height)
        .attr(
            "viewBox",
            format!("0 0 {} {}", number(width), number(height)),
        )
        .attr("overflow", "hidden");
    if let Some(background) = theme.background {
        svg.push(
            Element::new("rect")
                .num("width", width)
                .num("height", height)
                .paint("fill", background)
                .attr("stroke", "none"),
        );
    }
    svg.push(body);
    Rendered {
        svg: svg.write(),
        width,
        height,
        kind: DiagramKind::Reg,
        lanes: Vec::new(),
        warnings,
    }
}

/// A line from (`x1`, `y1`) to (`x2`, `y2`), rounded as upstream's `norm`.
pub(super) fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> Element {
    Element::new("line")
        .num("x1", js_round(x1))
        .num("y1", js_round(y1))
        .num("x2", js_round(x2))
        .num("y2", js_round(y2))
}

/// A field fill: `type` 2..=7 pick a theme colour, anything else the
/// untyped shade.
pub(super) fn fill(kind: Option<f64>, theme: &Theme) -> Color {
    kind.filter(|kind| kind.fract() == 0.0 && (2.0..=7.0).contains(kind))
        .and_then(|kind| theme.reg_fills.get(kind as usize - 2).copied())
        .unwrap_or(theme.reg_untyped_fill)
}

/// The text of a lane label for lane `index`.
pub(super) fn lane_label(label: &LaneLabel, index: usize) -> String {
    match label {
        LaneLabel::Fixed(text) => text.clone(),
        LaneLabel::Offset(offset) => crate::source::text::js_number(index as f64 + offset),
        LaneLabel::PerLane(labels) => labels
            .get(index)
            .cloned()
            .flatten()
            .unwrap_or_else(|| index.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_two_to_seven_take_a_colour() {
        let theme = Theme::light();
        assert_eq!(fill(Some(2.0), &theme), theme.reg_fills[0]);
        assert_eq!(fill(Some(7.0), &theme), theme.reg_fills[5]);
        assert_eq!(fill(Some(8.0), &theme), theme.reg_untyped_fill);
        assert_eq!(fill(Some(2.5), &theme), theme.reg_untyped_fill);
        assert_eq!(fill(None, &theme), theme.reg_untyped_fill);
    }

    #[test]
    fn lane_labels_fall_back_to_the_index() {
        let per_lane = LaneLabel::PerLane(vec![Some("lo".to_string()), None]);
        assert_eq!(lane_label(&per_lane, 0), "lo");
        assert_eq!(lane_label(&per_lane, 1), "1");
        assert_eq!(lane_label(&per_lane, 5), "5");
        assert_eq!(lane_label(&LaneLabel::Offset(32.0), 1), "33");
    }

    #[test]
    fn fields_are_placed_from_bit_zero() {
        let fields: Vec<RegField> = [8, 7, 5]
            .iter()
            .map(|&bits| RegField {
                bits,
                name: None,
                attrs: Vec::new(),
                kind: None,
                rotate: None,
                span: crate::error::Span::at(crate::error::Position::START),
            })
            .collect();
        let placed = place(&fields, 16);
        let bounds: Vec<(usize, usize, usize, usize)> = placed
            .iter()
            .map(|p| (p.lsb, p.msb, p.lsbm, p.msbm))
            .collect();
        assert_eq!(bounds, vec![(0, 7, 0, 7), (8, 14, 8, 14), (15, 19, 15, 3)]);
    }
}
