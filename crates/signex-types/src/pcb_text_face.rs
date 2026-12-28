//! How a board string is written (#4383): in the board's stroke font, or
//! in a TrueType family with its weight and slant; and whether it is
//! inverted, a filled box around the text with the glyphs cut out. Rules:
//! `docs/PCB_TOOLS.md`, "Board text fonts".
//!
//! Every key is written only when set, so a string written before #4383
//! keeps its bytes and is read as stroke text, not inverted.

use serde::{Deserialize, Serialize};

/// The inverted box's margin past the text when the string sets none, as a
/// share of the text height.
pub const INVERTED_MARGIN_EM: f64 = 0.2;

/// The face of a board string: its TrueType family, weight and slant, and
/// its inversion. The default is the stroke font, not inverted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BoardTextFace {
    /// The TrueType family the string is written in, as the source names
    /// it. None (or blank): the board's stroke font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// The bold face of `font`. The stroke font has one weight.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    /// The italic face of `font`. The stroke font has one slant.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    /// Written as a filled box with the glyphs cut out, stroke text or
    /// TrueType alike.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inverted: bool,
    /// How far the inverted box reaches past the text on every side, mm.
    /// None: [`INVERTED_MARGIN_EM`] of the text height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inverted_margin: Option<f64>,
}

impl BoardTextFace {
    /// Whether nothing is set: the string is stroke text, not inverted, and
    /// writes no key.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The TrueType family the string asks for, trimmed; None for the
    /// stroke font.
    pub fn family(&self) -> Option<&str> {
        self.font
            .as_deref()
            .map(str::trim)
            .filter(|family| !family.is_empty())
    }

    /// The inverted box's margin for a text `size_mm` high, mm: the
    /// string's own when it is finite and 0 or more, else the default share.
    pub fn inverted_margin_mm(&self, size_mm: f64) -> f64 {
        self.inverted_margin
            .filter(|margin| margin.is_finite() && *margin >= 0.0)
            .unwrap_or(size_mm * INVERTED_MARGIN_EM)
    }
}

/// What a string's glyphs are drawn from: change any of it and they are
/// drawn again. Where the string sits, its turn, side and inversion are
/// not in it: the glyphs are kept in the text's own frame.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphSource {
    pub content: String,
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    /// The cap height, mm, as the string is drawn (the default height when
    /// its own is not usable).
    pub size_mm: f64,
}

impl GlyphSource {
    /// What `text`'s glyphs are drawn from; None for stroke text.
    pub fn of(text: &crate::pcb::BoardText) -> Option<Self> {
        let family = text.face.family()?;
        Some(Self {
            content: text.text.clone(),
            family: family.to_owned(),
            bold: text.face.bold,
            italic: text.face.italic,
            size_mm: board_text_size_mm(text.font_size),
        })
    }
}

/// The cap height a board string is drawn at, mm: its own when finite and
/// above 0, else [`crate::pcb::PCB_DEFAULT_TEXT_SIZE_MM`].
pub fn board_text_size_mm(font_size: f64) -> f64 {
    if font_size.is_finite() && font_size > 0.0 {
        font_size
    } else {
        crate::pcb::PCB_DEFAULT_TEXT_SIZE_MM
    }
}

/// One filled piece of a glyph: its outer ring and the rings cut from it,
/// in the text's own frame (`x` mm along the line from the anchor, `y` mm
/// down from it), the line centred on the anchor as stroke text is.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphRegion {
    pub outline: Vec<crate::pcb::Point>,
    pub holes: Vec<Vec<crate::pcb::Point>>,
}

/// Derived, never saved: a string's glyphs as its TrueType face draws
/// them, filled by `update` (#4383; [`crate::pcb::BoardText::drawn_glyphs`]).
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnGlyphs {
    pub drawn_for: GlyphSource,
    pub regions: Vec<GlyphRegion>,
    /// The line's advance from its first glyph's origin to past its last,
    /// mm: the span an inverted box covers along the line.
    pub width_mm: f64,
}

#[cfg(test)]
#[path = "pcb_text_face_tests.rs"]
mod tests;
