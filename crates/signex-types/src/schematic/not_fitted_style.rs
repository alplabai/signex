//! The look a project picks for its not-fitted parts (#3393, mockup rows 32
//! and 59): seven styles, chosen once per project in Variant Manager ▸
//! Settings... and stored in the `.snxprj`. The canvas, the board, the SVG
//! and the PDF read what to draw from here, so they draw one look. Rules:
//! `docs/RENDERING_RULES.md`, "sch-not-fitted".

use super::{Aabb, LibSymbol, Point, SCHEMATIC_TEXT_MM, Symbol, marked_body_bounds};
use serde::{Deserialize, Serialize};

/// How a part that is not fitted in the active variant draws, in the
/// picker's order. The token on disk is the snake case name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotFittedStyle {
    /// Not drawn at all; the wires to it end open.
    Hidden,
    /// Drawn faint.
    Greyed,
    /// Drawn as fitted, under a cross.
    Cross,
    /// Drawn faint, under a cross (#1294); the default.
    #[default]
    GreyCross,
    /// A dashed box where the body is, with the designator only.
    Outline,
    /// Drawn as fitted, with an NF mark.
    Marked,
    /// Drawn as fitted, with a Δ badge.
    Delta,
}

/// The mark a style sets beside the body's top right corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotFittedBadge {
    /// "NF", in the error ink.
    NotFitted,
    /// "Δ", in the ink a variant's own value draws in.
    Delta,
}

impl NotFittedBadge {
    /// The badge's text. A drawing mark, not a word: it prints as it is in
    /// every language, as a designator does.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::NotFitted => "NF",
            Self::Delta => "\u{394}",
        }
    }
}

/// Height of a badge's text, mm: a field's size.
pub const NOT_FITTED_BADGE_TEXT_MM: f64 = SCHEMATIC_TEXT_MM;

impl NotFittedStyle {
    /// Every style, in the picker's order (card 1 first).
    pub const ALL: [Self; 7] = [
        Self::Hidden,
        Self::Greyed,
        Self::Cross,
        Self::GreyCross,
        Self::Outline,
        Self::Marked,
        Self::Delta,
    ];

    /// The part's body graphics, pins, pin text, body fill and value draw.
    #[must_use]
    pub fn draws_body(self) -> bool {
        !matches!(self, Self::Hidden | Self::Outline)
    }

    /// The designator draws.
    #[must_use]
    pub fn draws_designator(self) -> bool {
        self != Self::Hidden
    }

    /// What the body draws is greyed toward the paper ([`super::greyed_ink`]).
    #[must_use]
    pub fn greys(self) -> bool {
        matches!(self, Self::Greyed | Self::GreyCross)
    }

    /// A cross runs over the body ([`super::not_fitted_cross`]).
    #[must_use]
    pub fn crosses(self) -> bool {
        matches!(self, Self::Cross | Self::GreyCross)
    }

    /// A dashed box stands for the body ([`not_fitted_outline`]).
    #[must_use]
    pub fn outlines(self) -> bool {
        self == Self::Outline
    }

    /// The mark set beside the body, if any.
    #[must_use]
    pub fn badge(self) -> Option<NotFittedBadge> {
        match self {
            Self::Marked => Some(NotFittedBadge::NotFitted),
            Self::Delta => Some(NotFittedBadge::Delta),
            _ => None,
        }
    }
}

/// The four edges of the body box of `sym` (`marked_body_bounds`: no pins,
/// no text, its pictures' boxes counted), in world mm, for the Outline
/// style's dashed box. `None` when the symbol draws no body.
#[must_use]
pub fn not_fitted_outline(lib: &LibSymbol, sym: &Symbol) -> Option<[(Point, Point); 4]> {
    marked_body_bounds(lib, sym).map(|b| aabb_edges(&b))
}

/// The four edges of `b`, clockwise from its top left corner.
#[must_use]
pub fn aabb_edges(b: &Aabb) -> [(Point, Point); 4] {
    let corners = [
        Point::new(b.min_x, b.min_y),
        Point::new(b.max_x, b.min_y),
        Point::new(b.max_x, b.max_y),
        Point::new(b.min_x, b.max_y),
    ];
    [0, 1, 2, 3].map(|i| (corners[i], corners[(i + 1) % 4]))
}

/// Where a badge's text starts: the top right corner of the body box of
/// `sym`, the text set left aligned and bottom aligned on it, so it sits
/// above and right of the body. `None` when the symbol draws no body.
#[must_use]
pub fn not_fitted_badge_anchor(lib: &LibSymbol, sym: &Symbol) -> Option<Point> {
    marked_body_bounds(lib, sym).map(|b| Point::new(b.max_x, b.min_y))
}

#[cfg(test)]
#[path = "not_fitted_style_tests.rs"]
mod tests;
