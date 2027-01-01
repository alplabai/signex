//! Schematic directives on paper (#2656, #3397), drawn as on the canvas in
//! their own colour or else the directive colour (`no_connect`, #4358): a
//! Net Blanket as a dashed outline or in its own line style, over its own
//! fill at the back (#4423), a
//! Compile Mask as a dotted one, and a Net Parameters directive, a
//! Differential Pair and a Net Blanket's class label in their own Display
//! style (Box, Tag or Glyph only), each kind behind its own export option.
//! The marks come from the one lowering the canvas uses
//! (`signex_types::schematic::directive_drawing`). PDF pages and print are
//! drawn from these elements. Design note:
//! `docs/SCHEMATIC_DIRECTIVES.md`, "Drawing".

use signex_types::net_class::NetLineStyle;
use signex_types::schematic::{
    Aabb, DIRECTIVE_FLAG_TEXT_MM, Point, SCHEMATIC_NO_CONNECT_STROKE_MM, SchDirective,
    SchematicSheet, directive_drawing,
};

use signex_types::font::FaceStyle;

use super::family::{alias_for_family, styled_alias};
use super::labels::label_size_pt;
use super::wire_style::{line_marks, rgb};
use super::{SvgElement, SvgPathCommand, SvgStyle, SvgTextAlign, SvgTextVAlign, pt};
use crate::pdf::PdfOptions;
use crate::pdf::layout::PageTransform;
use crate::pdf::palette::SchematicPalette;

/// Whether the export options draw `directive`: each kind has its own option.
/// Net Blankets and Net Parameters are on by default, Compile Masks and
/// Differential Pairs off (decision of 2026-11-25).
fn is_drawn(directive: &SchDirective, opts: &PdfOptions) -> bool {
    match directive {
        SchDirective::Blanket { .. } => opts.include_blankets,
        SchDirective::NetParameters { .. } => opts.include_parameter_sets,
        SchDirective::CompileMask { .. } => opts.include_compile_masks,
        SchDirective::DiffPair { .. } => opts.include_diff_pairs,
    }
}

/// Append every directive of `sheet` the options draw to `elements`.
pub(super) fn push_directives(
    elements: &mut Vec<SvgElement>,
    sheet: &SchematicSheet,
    xform: &PageTransform,
    palette: &SchematicPalette,
    opts: &PdfOptions,
) {
    let style = SvgStyle {
        stroke_alpha: 1.0,
        stroke_rgb: Some(palette.no_connect),
        fill_rgb: None,
        stroke_width: (SCHEMATIC_NO_CONNECT_STROKE_MM * xform.mm_to_unit) as f32,
    };
    let plate_style = SvgStyle {
        fill_rgb: Some(palette.paper),
        ..style
    };
    let face = alias_for_family(
        None,
        sheet.font_family.as_deref(),
        "F3",
        signex_types::font::FaceStyle::REGULAR,
    );
    let drawn: Vec<&SchDirective> = (sheet.directives.iter())
        .filter(|d| is_drawn(d, opts))
        .collect();
    if drawn.is_empty() {
        return;
    }
    let nets = if opts.include_diff_pairs {
        signex_net::pair_tag_nets(sheet)
    } else {
        Default::default()
    };
    for directive in drawn {
        let net = nets.get(&directive.uuid()).map(String::as_str);
        // Paper is drawn at its own size: the pair glyph never grows.
        let marks = directive_drawing(directive, net, 1.0);
        // Its own colour, else the theme's directive colour (#4358).
        let ink = marks.color.map_or(palette.no_connect, rgb);
        let alpha = marks.color.map_or(1.0, |c| f32::from(c.a) / 255.0);
        let style = SvgStyle {
            stroke_rgb: Some(ink),
            stroke_alpha: alpha,
            ..style
        };
        let plate_style = SvgStyle {
            stroke_rgb: Some(ink),
            stroke_alpha: alpha,
            ..plate_style
        };
        let mut commands = Vec::new();
        if let Some(r) = directive.region() {
            let line = directive.region_line_style();
            for (a, b) in edges(&r) {
                push_marks(&mut commands, xform, a, b, line, style.stroke_width);
            }
        }
        // A plate covers the wire under it, so its glyph is drawn after it.
        if marks.plates.is_empty() {
            for (a, b) in &marks.strokes {
                push_segment(&mut commands, xform, *a, *b);
            }
        }
        if !commands.is_empty() {
            elements.push(SvgElement::Path { commands, style });
        }
        if !marks.plates.is_empty() {
            for plate in &marks.plates {
                elements.push(SvgElement::Path {
                    commands: closed(xform, plate),
                    style: plate_style,
                });
            }
            let mut glyph = Vec::new();
            for (a, b) in &marks.strokes {
                push_segment(&mut glyph, xform, *a, *b);
            }
            elements.push(SvgElement::Path {
                commands: glyph,
                style,
            });
        }
        for line in &marks.texts {
            // A Box's first line is bold, as on the canvas.
            let font_alias = styled_alias(
                face,
                FaceStyle {
                    bold: line.bold,
                    italic: false,
                },
            );
            elements.push(SvgElement::Text {
                x: xform.x(line.origin.x),
                y: xform.px_y(line.origin.y),
                font_alias,
                size_pt: label_size_pt(
                    DIRECTIVE_FLAG_TEXT_MM,
                    xform.mm_to_unit,
                    &opts.scale,
                    font_alias,
                ),
                align: SvgTextAlign::Left,
                v_align: SvgTextVAlign::Top,
                rotation_deg: 0.0,
                fill_rgb: ink,
                text: line.text.clone(),
            });
        }
    }
}

/// Append the see-through fill of every Net Blanket the options draw that
/// has one (#4423), mixed into the paper since the page has no alpha. They
/// go at the back, under the circuit and under what is placed behind it, so
/// what a blanket covers still prints; a black-and-white page prints none.
pub(super) fn push_blanket_fills(
    elements: &mut Vec<SvgElement>,
    sheet: &SchematicSheet,
    xform: &PageTransform,
    palette: &SchematicPalette,
    opts: &PdfOptions,
) {
    if opts.colour_mode == crate::pdf::ColourMode::BlackAndWhite {
        return;
    }
    for directive in sheet.directives.iter().filter(|d| is_drawn(d, opts)) {
        let (Some(fill), Some(r)) = (directive.region_fill_shown(), directive.region()) else {
            continue;
        };
        let alpha = f32::from(fill.a) / 255.0;
        let fill_rgb = super::note_style::rgb_over_paper(rgb(fill), alpha, palette.paper);
        let [a, b, c, d] = edges(&r).map(|(from, _)| from);
        elements.push(SvgElement::Path {
            commands: closed(xform, &[a, b, c, d]),
            style: SvgStyle {
                stroke_alpha: 1.0,
                stroke_rgb: None,
                fill_rgb: Some(fill_rgb),
                stroke_width: 0.0,
            },
        });
    }
}

/// The closed outline through `points`, in page units.
fn closed(xform: &PageTransform, points: &[Point]) -> Vec<SvgPathCommand> {
    let mut out = Vec::with_capacity(points.len() + 1);
    for (i, p) in points.iter().enumerate() {
        let at = pt(xform.x(p.x), xform.px_y(p.y));
        out.push(if i == 0 {
            SvgPathCommand::MoveTo(at)
        } else {
            SvgPathCommand::LineTo(at)
        });
    }
    out.push(SvgPathCommand::Close);
    out
}

/// The four edges of `r`.
fn edges(r: &Aabb) -> [(Point, Point); 4] {
    let corners = [
        Point::new(r.min_x, r.min_y),
        Point::new(r.max_x, r.min_y),
        Point::new(r.max_x, r.max_y),
        Point::new(r.min_x, r.max_y),
    ];
    [0, 1, 2, 3].map(|i| (corners[i], corners[(i + 1) % 4]))
}

fn push_segment(out: &mut Vec<SvgPathCommand>, xform: &PageTransform, a: Point, b: Point) {
    out.push(SvgPathCommand::MoveTo(pt(xform.x(a.x), xform.px_y(a.y))));
    out.push(SvgPathCommand::LineTo(pt(xform.x(b.x), xform.px_y(b.y))));
}

/// The edge `a`-`b` split into the marks of `line`, in page units.
fn push_marks(
    out: &mut Vec<SvgPathCommand>,
    xform: &PageTransform,
    a: Point,
    b: Point,
    line: NetLineStyle,
    width: f32,
) {
    let from = (f64::from(xform.x(a.x)), f64::from(xform.px_y(a.y)));
    let to = (f64::from(xform.x(b.x)), f64::from(xform.px_y(b.y)));
    for (p, q) in line_marks(from, to, line, f64::from(width)) {
        out.push(SvgPathCommand::MoveTo(pt(p.0 as f32, p.1 as f32)));
        out.push(SvgPathCommand::LineTo(pt(q.0 as f32, q.1 as f32)));
    }
}

#[cfg(test)]
#[path = "directives_tests.rs"]
mod tests;
