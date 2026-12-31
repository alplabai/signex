//! Symbol emitters — library body graphics and pins.
//!
//! Body graphics, pin stubs and pin edge marks come from the shared
//! `lower_placed_symbol` lowering, the same list the canvas draws. Pin numbers and names come from
//! the shared `lower_pin_labels`, with the expression text evaluated here.

use super::family::{project_alias_for_family, styled_alias};
use super::geometry::{arc_path_commands, circle_path};
use super::labels::{halign_to_svg, valign_to_svg};
use super::not_fitted::NotFitted;
use super::text::{face_em_pt, glyph_em_pt};
use super::*;
use crate::pdf::layout::PageTransform;
use crate::pdf::optional_content::{LayerSpans, PdfLayer};
use crate::pdf::palette::SchematicPalette;
use signex_types::markup::ExpressionEvalContext;
use signex_types::schematic::{
    BodyFillShape, FillType, LibSymbol, PinLabelKind, PinMark, Point, SchematicDefaults,
    SchematicSheet, Symbol, SymbolPrimitive, default_body_fill_shapes, lower_pin_labels,
    lower_placed_symbol,
};
use signex_types::variables::{Resolver, TextTable};
use std::collections::{HashMap, HashSet};

/// The PDF layer of a symbol's drawing: a power port's, a not-fitted
/// part's (one in `not_fitted`) or a part's.
pub(super) fn symbol_layer(sym: &Symbol, not_fitted: &HashSet<uuid::Uuid>) -> PdfLayer {
    if sym.is_power {
        PdfLayer::PowerPorts
    } else if not_fitted.contains(&sym.uuid) {
        PdfLayer::NotFittedParts
    } else {
        PdfLayer::Parts
    }
}

/// The default body fill of every symbol on the sheet
/// (`default_body_fill_shapes`), fill only, in `palette.symbol_body_tint`.
/// Emitted before the wires and the symbols, as the canvas draws fills under
/// every stroke; nothing when the tint is `None`. A symbol in
/// `not_fitted.drawn` fills greyed when its style greys (#1294) and not at
/// all when it draws no body (#3393); a fill is in the Parts layer, or in
/// the Not-fitted parts layer for a symbol in `not_fitted.in_variant`
/// (#2610).
pub(super) fn push_symbol_body_fills(
    out: &mut Vec<SvgElement>,
    sheet: &SchematicSheet,
    xform: &PageTransform,
    palette: &SchematicPalette,
    not_fitted: &NotFitted,
    layers: &mut LayerSpans,
) {
    let Some(tint) = palette.symbol_body_tint else {
        return;
    };
    let px = |p: &Point| pt(xform.x(p.x), xform.px_y(p.y));
    for sym in &sheet.symbols {
        let look = not_fitted.look_of(sym);
        if look.is_some_and(|look| !look.draws_body()) {
            continue;
        }
        let start = out.len();
        let layer = if not_fitted.in_variant.contains(&sym.uuid) {
            PdfLayer::NotFittedParts
        } else {
            PdfLayer::Parts
        };
        let style = SvgStyle {
            stroke_alpha: 1.0,
            stroke_rgb: None,
            fill_rgb: Some(if look.is_some_and(|look| look.greys()) {
                super::not_fitted::greyed_rgb(tint, palette.paper)
            } else {
                tint
            }),
            stroke_width: 0.0,
        };
        for shape in default_body_fill_shapes(sheet.body_of(sym), sym) {
            out.push(match shape {
                BodyFillShape::Polygon(points) => {
                    let mut commands: Vec<SvgPathCommand> = points
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            if i == 0 {
                                SvgPathCommand::MoveTo(px(p))
                            } else {
                                SvgPathCommand::LineTo(px(p))
                            }
                        })
                        .collect();
                    commands.push(SvgPathCommand::Close);
                    SvgElement::Path { commands, style }
                }
                BodyFillShape::Circle { center, radius } => circle_path(
                    xform.x(center.x),
                    xform.px_y(center.y),
                    (radius * xform.mm_to_unit) as f32,
                    style,
                ),
            });
        }
        layers.mark(layer, start..out.len());
    }
}

/// Emit one `SvgElement` per primitive of the symbol's shared lowering
/// (`lower_placed_symbol`): body graphics and pin stubs. The canvas draws the same
/// list, so the two cannot disagree on angle, mirror, unit or visibility.
/// An RGBA byte colour as the SVG's 0-1 RGB; alpha is not drawn.
fn rgba_to_rgb(rgba: [u8; 4]) -> (f32, f32, f32) {
    let channel = |c: u8| f32::from(c) / 255.0;
    (channel(rgba[0]), channel(rgba[1]), channel(rgba[2]))
}

pub(super) fn push_symbol_lib_graphics(
    out: &mut Vec<SvgElement>,
    sym: &Symbol,
    lib: Option<&LibSymbol>,
    xform: &PageTransform,
    palette: &SchematicPalette,
    defaults: &SchematicDefaults,
    faces: &crate::ProjectFaces,
) {
    let px = |p: &Point| pt(xform.x(p.x), xform.px_y(p.y));
    // A power port draws in the theme's power colour, as on the canvas (#2091).
    let (body_rgb, pin_rgb) = if sym.is_power {
        (palette.power_label, palette.power_label)
    } else {
        (palette.symbol_stroke, palette.pin)
    };
    // The author's fill colour replaces the theme's body fill (#2512).
    let style = |width: f64, fill: FillType, fill_color: Option<[u8; 4]>| SvgStyle {
        stroke_alpha: 1.0,
        stroke_rgb: Some(body_rgb),
        fill_rgb: fill_to_rgb(
            fill,
            body_rgb,
            fill_color.map_or(palette.symbol_fill, rgba_to_rgb),
        ),
        stroke_width: (defaults.symbol_line_mm(width) * xform.mm_to_unit) as f32,
    };
    for primitive in lower_placed_symbol(lib, sym, defaults) {
        match primitive {
            SymbolPrimitive::Path {
                points,
                closed,
                width,
                fill,
                fill_color,
            } => {
                let mut cmds = Vec::with_capacity(points.len() + 1);
                for (i, p) in points.iter().enumerate() {
                    cmds.push(if i == 0 {
                        SvgPathCommand::MoveTo(px(p))
                    } else {
                        SvgPathCommand::LineTo(px(p))
                    });
                }
                if closed {
                    cmds.push(SvgPathCommand::Close);
                }
                out.push(SvgElement::Path {
                    commands: cmds,
                    style: style(width, fill, fill_color),
                });
            }
            SymbolPrimitive::Circle {
                center,
                radius,
                width,
                fill,
                fill_color,
            } => out.push(circle_path(
                xform.x(center.x),
                xform.px_y(center.y),
                (radius * xform.mm_to_unit) as f32,
                style(width, fill, fill_color),
            )),
            SymbolPrimitive::Arc {
                start,
                mid,
                end,
                width,
                fill,
                fill_color,
            } => {
                let mut cmds = arc_path_commands(px(&start), px(&mid), px(&end));
                if matches!(fill, FillType::Outline | FillType::Background) {
                    cmds.push(SvgPathCommand::Close);
                }
                out.push(SvgElement::Path {
                    commands: cmds,
                    style: style(width, fill, fill_color),
                });
            }
            SymbolPrimitive::Text {
                text,
                position,
                rotation_deg,
                size,
                h_align,
                v_align,
                style: face,
                family,
            } => {
                let font_alias = match family.as_deref() {
                    Some(own) => project_alias_for_family(faces, (Some(own), None), "F1", face),
                    None => styled_alias("F1", face),
                };
                out.push(SvgElement::Text {
                    x: xform.x(position.x),
                    y: xform.px_y(position.y),
                    font_alias,
                    size_pt: face_em_pt(faces, font_alias, size, xform.mm_to_unit),
                    align: halign_to_svg(h_align),
                    v_align: valign_to_svg(v_align),
                    rotation_deg: rotation_deg as f32,
                    fill_rgb: if sym.is_power {
                        body_rgb
                    } else {
                        (0.15, 0.15, 0.15)
                    },
                    text: normalize_standard_text(&text),
                });
            }
            SymbolPrimitive::Pin { tip, body, width } => out.push(SvgElement::Path {
                commands: vec![
                    SvgPathCommand::MoveTo(px(&tip)),
                    SvgPathCommand::LineTo(px(&body)),
                ],
                style: SvgStyle {
                    stroke_alpha: 1.0,
                    stroke_rgb: Some(pin_rgb),
                    fill_rgb: None,
                    stroke_width: (defaults.symbol_line_mm(width) * xform.mm_to_unit) as f32,
                },
            }),
            SymbolPrimitive::PinMark { mark, width } => {
                let style = SvgStyle {
                    stroke_alpha: 1.0,
                    stroke_rgb: Some(pin_rgb),
                    fill_rgb: None,
                    stroke_width: (defaults.symbol_line_mm(width) * xform.mm_to_unit) as f32,
                };
                if let PinMark::Bubble { center, radius } = &mark {
                    out.push(circle_path(
                        xform.x(center.x),
                        xform.px_y(center.y),
                        (radius * xform.mm_to_unit) as f32,
                        style,
                    ));
                }
                for stroke in mark.open_strokes() {
                    let mut commands = Vec::with_capacity(stroke.len());
                    for (i, p) in stroke.iter().enumerate() {
                        commands.push(if i == 0 {
                            SvgPathCommand::MoveTo(px(p))
                        } else {
                            SvgPathCommand::LineTo(px(p))
                        });
                    }
                    out.push(SvgElement::Path { commands, style });
                }
            }
        }
    }
}

/// Pin numbers and names, placed by the shared `lower_pin_labels` the canvas
/// also draws.
pub(super) fn push_symbol_pins(
    out: &mut Vec<SvgElement>,
    sym: &Symbol,
    lib: &LibSymbol,
    xform: &PageTransform,
    eval_ctx: &ExpressionEvalContext<'_>,
    pin_net_names: Option<&HashMap<String, String>>,
    palette: &SchematicPalette,
) {
    let pin_nets = pin_net_names.map(TextTable);
    for label in lower_pin_labels(lib, sym) {
        let mut pin_eval_ctx = eval_ctx.clone();
        pin_eval_ctx.current_pin = Some(label.pin_number.as_str());
        pin_eval_ctx.net_name_by_pin = pin_nets.as_ref().map(|t| t as &dyn Resolver);
        let (font_alias, fill_rgb) = match label.kind {
            PinLabelKind::Name => ("F1", palette.pin),
            PinLabelKind::Number => ("F3", palette.field_text),
        };
        out.push(SvgElement::Text {
            x: xform.x(label.position.x),
            y: xform.px_y(label.position.y),
            font_alias,
            size_pt: glyph_em_pt(
                font_alias,
                signex_types::schematic::SCHEMATIC_TEXT_MM,
                xform.mm_to_unit,
            ),
            align: halign_to_svg(label.h_align),
            v_align: valign_to_svg(label.v_align),
            rotation_deg: label.rotation_rad.to_degrees() as f32,
            fill_rgb,
            text: normalize_standard_text_with_ctx(&label.text, &pin_eval_ctx),
        });
    }
}

#[cfg(test)]
#[path = "symbols_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "symbol_text_style_tests.rs"]
mod symbol_text_style_tests;

#[cfg(test)]
#[path = "pin_mark_tests.rs"]
mod pin_mark_tests;
