// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/insert-svg-template.js, lib/render-any.js, lib/render-signal.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! The SVG document. Colours are inline presentation attributes (no CSS),
//! so the drawing looks the same in every SVG reader; brick shapes are
//! defined once in `<defs>` and placed with `<use>`.

mod arcs;
mod gaps;
mod groups;
mod label;
mod lanes;
mod marks;
mod over_under;
mod piece_wise;
pub(crate) mod text;
mod threshold;

use std::collections::BTreeSet;

use crate::document::{DiagramKind, Document};
use crate::error::{Span, Warning};
use crate::layout::{Layout, layout};
use crate::skin::{brick_def, translate};
use crate::svg::Element;
use crate::theme::Theme;

const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";
const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";

/// How to draw, apart from the theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderOptions {
    /// Prefixes every id in the SVG, so several diagrams can share one HTML
    /// page. Letters, digits, `-` and `_`, starting with a letter; anything
    /// else falls back to `wd`.
    pub id_prefix: String,
    /// Lanes (by index, spacers included) drawn on a highlight band.
    pub highlight_lanes: Vec<usize>,
}

impl Default for RenderOptions {
    fn default() -> RenderOptions {
        RenderOptions {
            id_prefix: "wd".to_string(),
            highlight_lanes: Vec::new(),
        }
    }
}

/// A rectangle in SVG user units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Where a lane was drawn, for hit testing and cross-probing.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneInfo {
    pub index: usize,
    /// The name as plain text; empty for a spacer or an unnamed lane.
    pub name: String,
    /// The names of the groups around it, outermost first.
    pub group_path: Vec<String>,
    /// The lane's row across the waves.
    pub band: Rect,
    /// The lane object in the source.
    pub span: Span,
}

/// A drawn diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    /// A standalone `<svg>` document.
    pub svg: String,
    pub width: f64,
    pub height: f64,
    pub kind: DiagramKind,
    pub lanes: Vec<LaneInfo>,
    pub warnings: Vec<Warning>,
}

/// Element ids, all under one prefix.
pub(crate) struct Ids {
    prefix: String,
}

impl Ids {
    fn new(prefix: &str) -> Ids {
        let valid = prefix
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && prefix
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        Ids {
            prefix: if valid { prefix } else { "wd" }.to_string(),
        }
    }

    pub fn id(&self, name: &str) -> String {
        format!("{}-{}", self.prefix, name)
    }

    pub fn href(&self, name: &str) -> String {
        format!("#{}-{}", self.prefix, name)
    }

    pub fn url(&self, name: &str) -> String {
        format!("url(#{}-{})", self.prefix, name)
    }
}

/// The width and height [`render_document`] gives `document`: a timing
/// diagram's from the layout alone, with no SVG built. A register
/// diagram's size comes from its drawn ink, so it is rendered whole, SVG
/// included.
pub(crate) fn rendered_size(document: &Document, theme: &Theme) -> (f64, f64) {
    if let Some(reg) = &document.reg {
        let drawn = crate::reg::render(reg, theme, Vec::new());
        return (drawn.width, drawn.height);
    }
    let layout = layout(document, theme);
    let width = layout.width + threshold::extra_width(document, &layout, theme);
    (width, layout.height)
}

/// Draws `document`.
pub(crate) fn render_document(
    document: &Document,
    theme: &Theme,
    options: &RenderOptions,
) -> Rendered {
    if let Some(reg) = &document.reg {
        return crate::reg::render(reg, theme, document.warnings.clone());
    }
    let mut layout = layout(document, theme);
    layout.width += threshold::extra_width(document, &layout, theme);
    let ids = Ids::new(&options.id_prefix);
    let gaps = gaps::gaps(document, &layout, theme, &ids);
    let uses_break_mark = gaps.uses_break_mark;
    let clipped = clipped(document, &layout, theme, &ids, gaps.element);
    let mut defs = defs(document, theme, &ids, uses_break_mark);
    if clipped.is_some() {
        defs.push(waves_clip(&layout, &ids));
    }
    let mut waves = Element::new("g").attr(
        "transform",
        translate(layout.waves_left(), layout.top() + 0.5),
    );
    for &index in &options.highlight_lanes {
        if index < layout.lanes {
            waves.push(highlight(&layout, theme, index));
        }
    }
    waves.push(marks::marks(document, &layout, theme));
    for lane in lanes::lanes(document, &layout, theme, &ids) {
        waves.push(lane);
    }
    if let Some(levels) = threshold::thresholds(document, &layout, theme) {
        waves.push(levels);
    }
    if let Some(arcs) = arcs::arcs(document, &layout, theme, &ids) {
        waves.push(arcs);
    }
    if let Some(clipped) = clipped {
        waves.push(clipped);
    }
    let mut svg = root(&layout, theme).child(defs);
    if let Some(background) = theme.background {
        svg.push(
            Element::new("rect")
                .num("width", layout.width)
                .num("height", layout.height)
                .paint("fill", background)
                .attr("stroke", "none"),
        );
    }
    svg.push(waves);
    if let Some(groups) = groups::groups(document, &layout, theme) {
        svg.push(groups);
    }
    Rendered {
        svg: svg.write(),
        width: layout.width,
        height: layout.height,
        kind: document.kind(),
        lanes: lane_infos(document, &layout),
        warnings: document.warnings.clone(),
    }
}

fn root(layout: &Layout, theme: &Theme) -> Element {
    Element::new("svg")
        .attr("xmlns", SVG_NAMESPACE)
        .attr("xmlns:xlink", XLINK_NAMESPACE)
        .num("width", layout.width)
        .num("height", layout.height)
        .attr(
            "viewBox",
            format!(
                "0 0 {} {}",
                crate::svg::number(layout.width),
                crate::svg::number(layout.height)
            ),
        )
        .attr("overflow", "hidden")
        .attr("font-family", theme.font.family.clone())
        .num("font-size", theme.font.size_px())
}

/// The brick shapes the lanes use, the gap mark and the arrow markers.
fn defs(document: &Document, theme: &Theme, ids: &Ids, has_gaps: bool) -> Element {
    let used: BTreeSet<&str> = document
        .lanes
        .iter()
        .flat_map(|lane| lane.bricks.iter().map(String::as_str))
        .collect();
    let vscale = document.source.config.vscale;
    let mut defs = Element::new("defs");
    for id in used {
        defs.push(brick_def(id, ids.id(id), theme, vscale));
    }
    if has_gaps {
        defs.push(brick_def("gap", ids.id("gap"), theme, vscale));
    }
    if !document.resolved.arcs.is_empty() {
        for marker in arcs::markers(theme, ids) {
            defs.push(marker);
        }
    }
    defs
}

/// Bars, gap marks and piece-wise paths, in one group clipped to the wave
/// area (`waves_clip`), or `None` when there are none.
fn clipped(
    document: &Document,
    layout: &Layout,
    theme: &Theme,
    ids: &Ids,
    gap_marks: Option<Element>,
) -> Option<Element> {
    let mut group = Element::new("g").attr("clip-path", ids.url("waves"));
    for (index, lane) in document.source.lanes.iter().enumerate() {
        let bars = over_under::over_under(lane, layout, theme);
        if !bars.is_empty() {
            group.push(
                Element::new("g")
                    .attr(
                        "transform",
                        translate(0.0, layout.y0 + index as f64 * layout.yo),
                    )
                    .children(bars),
            );
        }
    }
    if let Some(gap_marks) = gap_marks {
        group.push(gap_marks);
    }
    if let Some(paths) = piece_wise::piece_wise(document, layout, theme) {
        group.push(paths);
    }
    (!group.is_empty()).then_some(group)
}

/// The wave area, `0..wave_width()` across and the whole SVG down, in the
/// waves group's coordinates.
fn waves_clip(layout: &Layout, ids: &Ids) -> Element {
    Element::new("clipPath").attr("id", ids.id("waves")).child(
        Element::new("rect")
            .num("x", 0.0)
            .num("y", -(layout.top() + 0.5))
            .num("width", layout.wave_width())
            .num("height", layout.height),
    )
}

fn highlight(layout: &Layout, theme: &Theme, index: usize) -> Element {
    Element::new("rect")
        .num("y", index as f64 * layout.yo)
        .num("width", layout.xmax * layout.xs)
        .num("height", layout.yo)
        .paint("fill", theme.highlight)
}

fn lane_infos(document: &Document, layout: &Layout) -> Vec<LaneInfo> {
    document
        .lane_names()
        .into_iter()
        .map(|lane| LaneInfo {
            band: Rect {
                x: layout.waves_left(),
                y: layout.top() + 0.5 + lane.index as f64 * layout.yo,
                width: layout.xmax * layout.xs,
                height: layout.yo,
            },
            index: lane.index,
            name: lane.name,
            group_path: lane.group_path,
            span: lane.span,
        })
        .collect()
}
