//! Not-fitted parts on the page (#1294): which parts the page draws as not
//! fitted, and the project's style they draw in (#3393): the grey, the
//! cross, the Outline style's dashed box and the NF or Δ badge. The look is
//! the one rule in `signex_types::schematic::not_fitted` and
//! `not_fitted_style`, the canvas's too.

use std::collections::HashSet;

use super::*;
use crate::SheetSnapshot;
use crate::pdf::PdfOptions;
use crate::pdf::layout::PageTransform;
use crate::pdf::palette::SchematicPalette;
use signex_types::net_class::NetLineStyle;
use signex_types::project::VariantSettings;
use signex_types::schematic::{
    Aabb, LibSymbol, NOT_FITTED_BADGE_TEXT_MM, NOT_FITTED_CROSS_WIDTH_SCALE,
    NOT_FITTED_PAPER_SHARE, NotFittedBadge, NotFittedStyle, Point, SchematicDefaults, Symbol,
    aabb_edges, greyed_ink, marked_body_bounds, not_fitted_cross,
};

/// The symbols of one page whose part is not fitted in the printed variant
/// (`opts.variant`), read by one rule for both uses.
#[derive(Debug, Default)]
pub(super) struct NotFitted {
    /// They print in the Not-fitted parts PDF layer (#2610).
    pub in_variant: HashSet<uuid::Uuid>,
    /// They draw as not fitted (#1294): `in_variant`, or none while
    /// `opts.draw_not_fitted` is off.
    pub drawn: HashSet<uuid::Uuid>,
    /// The project's not-fitted style `drawn` draws in (#3393).
    pub style: NotFittedStyle,
}

impl NotFitted {
    /// The style `sym` draws in, when it draws as not fitted.
    pub(super) fn look_of(&self, sym: &Symbol) -> Option<NotFittedStyle> {
        self.drawn.contains(&sym.uuid).then_some(self.style)
    }

    /// Whether `sym`'s body draws: fitted, or not fitted in a style that
    /// draws it. Its pictures draw when it does (#4373).
    pub(super) fn draws_body_of(&self, sym: &Symbol) -> bool {
        self.look_of(sym).is_none_or(NotFittedStyle::draws_body)
    }
}

/// The not-fitted symbols of `sheet`. Read only when something uses them:
/// a layered PDF or the not-fitted look.
pub(super) fn not_fitted_on_page(
    sheet: &SheetSnapshot,
    opts: &PdfOptions,
    inputs: Option<&SvgEvaluatorInputs<'_>>,
) -> NotFitted {
    not_fitted_with(
        sheet,
        opts,
        inputs.and_then(|inputs| inputs.variant_settings),
        inputs.and_then(|inputs| inputs.placed_fits),
    )
}

/// [`not_fitted_on_page`] from the project's variant `settings` and the
/// export's `fits` (`None` decides the page on its own).
pub(super) fn not_fitted_with(
    sheet: &SheetSnapshot,
    opts: &PdfOptions,
    settings: Option<&VariantSettings>,
    fits: Option<&crate::PlacedFits>,
) -> NotFitted {
    if !opts.draw_not_fitted && opts.layers.is_none() {
        return NotFitted::default();
    }
    let in_variant = variant_not_fitted(sheet, opts, settings, fits);
    let drawn = if opts.draw_not_fitted {
        in_variant.clone()
    } else {
        HashSet::new()
    };
    let style = settings
        .map(VariantSettings::not_fitted_style)
        .unwrap_or_default();
    NotFitted {
        in_variant,
        drawn,
        style,
    }
}

/// The symbols of `sheet` not fitted in the printed variant.
fn variant_not_fitted(
    sheet: &SheetSnapshot,
    opts: &PdfOptions,
    settings: Option<&VariantSettings>,
    fits: Option<&crate::PlacedFits>,
) -> HashSet<uuid::Uuid> {
    let sheets_only = VariantSettings::default();
    let settings = settings.unwrap_or(&sheets_only);
    let variant = opts.variant.as_deref();
    match fits {
        Some(fits) => fits.not_fitted_on(&sheet.schematic, &sheet.placement, variant, settings),
        None => crate::variant_fit::not_fitted_symbols(
            &sheet.schematic,
            &sheet.placement,
            variant,
            settings,
        ),
    }
}

/// `rgb` greyed toward `paper`.
pub(super) fn greyed_rgb(rgb: (f32, f32, f32), paper: (f32, f32, f32)) -> (f32, f32, f32) {
    let [r, g, b] = greyed_ink([rgb.0, rgb.1, rgb.2], [paper.0, paper.1, paper.2]);
    (r, g, b)
}

/// Grey every stroke, fill and text of `elements` (one part's drawing).
pub(super) fn grey_elements(elements: &mut [SvgElement], paper: (f32, f32, f32)) {
    for element in elements {
        match element {
            SvgElement::Path { style, .. } => {
                for rgb in [style.stroke_rgb.as_mut(), style.fill_rgb.as_mut()]
                    .into_iter()
                    .flatten()
                {
                    *rgb = greyed_rgb(*rgb, paper);
                }
            }
            SvgElement::Text { fill_rgb, .. } => *fill_rgb = greyed_rgb(*fill_rgb, paper),
            // A part's picture (#4373) lets the paper show through by the
            // share `greyed_ink` moves an ink toward it: the same blend.
            SvgElement::Image { opacity, .. } => *opacity *= 1.0 - NOT_FITTED_PAPER_SHARE,
        }
    }
}

/// Half the side of the placeholder box a symbol whose library is missing
/// draws, centred on its position, in mm.
pub(super) const MISSING_LIBRARY_BOX_HALF_MM: f64 = 5.0;

/// The cross over `sym`'s body, in the theme's error ink, not greyed. With no
/// library (`lib` is `None`) it crosses the placeholder box instead, as the
/// canvas does.
pub(super) fn push_not_fitted_cross(
    out: &mut Vec<SvgElement>,
    sym: &Symbol,
    lib: Option<&LibSymbol>,
    xform: &PageTransform,
    palette: &SchematicPalette,
    defaults: &SchematicDefaults,
) {
    let strokes = match lib {
        Some(lib) => not_fitted_cross(lib, sym),
        None => Some(missing_library_box_cross(sym)),
    };
    let Some(strokes) = strokes else {
        return;
    };
    let width = defaults.symbol_line_mm(0.0) * NOT_FITTED_CROSS_WIDTH_SCALE * xform.mm_to_unit;
    for (a, b) in strokes {
        out.push(SvgElement::Path {
            commands: vec![
                SvgPathCommand::MoveTo(pt(xform.x(a.x), xform.px_y(a.y))),
                SvgPathCommand::LineTo(pt(xform.x(b.x), xform.px_y(b.y))),
            ],
            style: SvgStyle {
                stroke_alpha: 1.0,
                stroke_rgb: Some(palette.error),
                fill_rgb: None,
                stroke_width: width as f32,
            },
        });
    }
}

/// The marks `style` sets on `sym`, a not-fitted part, after its own
/// drawing: the cross ([`push_not_fitted_cross`]), the Outline style's
/// dashed box in the greyed symbol ink, and the NF badge (error ink) or the
/// Δ badge (value ink) above the body's top right corner (#3393). With no
/// library the placeholder box stands for the body.
pub(super) fn push_not_fitted_marks(
    out: &mut Vec<SvgElement>,
    sym: &Symbol,
    lib: Option<&LibSymbol>,
    style: NotFittedStyle,
    xform: &PageTransform,
    palette: &SchematicPalette,
    defaults: &SchematicDefaults,
) {
    if style.crosses() {
        push_not_fitted_cross(out, sym, lib, xform, palette, defaults);
    }
    let body = match lib {
        Some(lib) => marked_body_bounds(lib, sym),
        None => Some(missing_library_box(sym)),
    };
    let Some(body) = body else {
        return;
    };
    if style.outlines() {
        let width = defaults.symbol_line_mm(0.0) * xform.mm_to_unit;
        let mut commands = Vec::new();
        for (a, b) in aabb_edges(&body) {
            let from = (f64::from(xform.x(a.x)), f64::from(xform.px_y(a.y)));
            let to = (f64::from(xform.x(b.x)), f64::from(xform.px_y(b.y)));
            for (p, q) in super::wire_style::line_marks(from, to, NetLineStyle::Dashed, width) {
                commands.push(SvgPathCommand::MoveTo(pt(p.0 as f32, p.1 as f32)));
                commands.push(SvgPathCommand::LineTo(pt(q.0 as f32, q.1 as f32)));
            }
        }
        out.push(SvgElement::Path {
            commands,
            style: SvgStyle {
                stroke_alpha: 1.0,
                stroke_rgb: Some(greyed_rgb(palette.symbol_stroke, palette.paper)),
                fill_rgb: None,
                stroke_width: width as f32,
            },
        });
    }
    if let Some(badge) = style.badge() {
        out.push(SvgElement::Text {
            x: xform.x(body.max_x),
            y: xform.px_y(body.min_y),
            font_alias: "F2",
            size_pt: super::text::glyph_em_pt("F2", NOT_FITTED_BADGE_TEXT_MM, xform.mm_to_unit),
            align: SvgTextAlign::Left,
            v_align: SvgTextVAlign::Bottom,
            rotation_deg: 0.0,
            fill_rgb: match badge {
                NotFittedBadge::NotFitted => palette.error,
                NotFittedBadge::Delta => palette.value,
            },
            text: badge.text().to_string(),
        });
    }
}

/// `sym`'s missing-library placeholder box, in world mm.
fn missing_library_box(sym: &Symbol) -> Aabb {
    let half = MISSING_LIBRARY_BOX_HALF_MM;
    let (x, y) = (sym.position.x, sym.position.y);
    Aabb {
        min_x: x - half,
        min_y: y - half,
        max_x: x + half,
        max_y: y + half,
    }
}

/// The two corner-to-corner strokes of `sym`'s missing-library box.
fn missing_library_box_cross(sym: &Symbol) -> [(Point, Point); 2] {
    let half = MISSING_LIBRARY_BOX_HALF_MM;
    let (x, y) = (sym.position.x, sym.position.y);
    [
        (
            Point::new(x - half, y - half),
            Point::new(x + half, y + half),
        ),
        (
            Point::new(x - half, y + half),
            Point::new(x + half, y - half),
        ),
    ]
}

#[cfg(test)]
#[path = "not_fitted_tests.rs"]
mod tests;
