//! What a not-fitted part draws over or in place of its body on the canvas,
//! by the project's style (#3393): the cross (#1294), the Outline style's
//! dashed box, or the NF or Δ badge. Which parts of the symbol still draw is
//! the style's own answer (`NotFittedStyle::draws_body`). The SVG and PDF
//! draw the same marks from the same geometry
//! (`signex_types::schematic::not_fitted_style`). Rules:
//! `docs/RENDERING_RULES.md`, "sch-not-fitted".

use super::symbol::{SymbolSink, SymbolStyle, push_not_fitted_cross};
use super::*;
use signex_types::schematic::{
    LibSymbol, NOT_FITTED_BADGE_TEXT_MM, NotFittedBadge, NotFittedStyle, not_fitted_badge_anchor,
    not_fitted_outline,
};

/// The inks of the marks.
pub(super) struct MarkInks {
    /// The cross and the NF badge: the theme's error ink.
    pub error: Color,
    /// The Outline style's dashed box: the body ink greyed.
    pub outline: Color,
    /// The Δ badge: the ink a variant's own value draws in.
    pub delta: Color,
}

/// Push the marks `style` sets on `symbol`, a not-fitted part, into `sink`;
/// the dashed box's edges are recorded in `line_styles`. Nothing for a
/// symbol that draws no body.
pub(super) fn push_marks(
    lib: Option<&LibSymbol>,
    symbol: &Symbol,
    style: NotFittedStyle,
    inks: &MarkInks,
    look: &SymbolStyle,
    sink: &mut SymbolSink<'_>,
    line_styles: &mut HashMap<u64, NetLineStyle>,
) {
    if style.crosses() {
        push_not_fitted_cross(lib, symbol, inks.error, look, sink);
    }
    let Some(lib) = lib else {
        return;
    };
    if style.outlines()
        && let Some(edges) = not_fitted_outline(lib, symbol)
    {
        for (i, (p0, p1)) in edges.into_iter().enumerate() {
            let id = look.id.wrapping_add(i as u64);
            sink.wires.push(WireInput {
                id,
                p0: [p0.x as f32, p0.y as f32],
                p1: [p1.x as f32, p1.y as f32],
                // An unset symbol line's width (#2026).
                width_mm: look.defaults.symbol_line_mm(0.0) as f32,
                explicit_color: Some(to_rgba(inks.outline)),
            });
            line_styles.insert(id, NetLineStyle::Dashed);
        }
    }
    if let Some(badge) = style.badge()
        && let Some(at) = not_fitted_badge_anchor(lib, symbol)
    {
        let color = match badge {
            NotFittedBadge::NotFitted => inks.error,
            NotFittedBadge::Delta => inks.delta,
        };
        sink.texts.push(TextInput {
            content: badge.text().to_string(),
            position: [at.x as f32, at.y as f32],
            size_mm: NOT_FITTED_BADGE_TEXT_MM as f32,
            color: to_rgba(color),
            bold: true,
            italic: false,
            family: look.family.clone(),
            rotation_rad: 0.0,
            h_align: HAlign::Left,
            v_align: VAlign::Bottom,
        });
    }
}
