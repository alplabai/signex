//! How a board string is written (#4383): in the board's stroke font, or
//! in a TrueType family with its weight and slant; and whether it is
//! inverted, a filled box around the text with the glyphs cut out. Rules:
//! `docs/PCB_TOOLS.md`, "Fonts and inverted strings".
//!
//! Every key is written only when set, so a string written before #4383
//! keeps its bytes and is read as stroke text, not inverted.

use serde::{Deserialize, Serialize};

/// The inverted box's margin past the text when the string sets none, as a
/// share of the text height.
pub const INVERTED_MARGIN_EM: f64 = 0.2;

/// The largest inverted margin a string may set, mm; the panel and the
/// command refuse more, and a larger one read from a file draws nothing.
pub const MAX_INVERTED_MARGIN_MM: f64 = 100.0;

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
    /// The inverted box's saved size (#4585): the knockout is this box,
    /// centred on the ink, whatever the text's length, not the ink grown
    /// by the margin. None: the ink grown by the margin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inverted_box: Option<InvertedBox>,
}

/// The largest side a saved inverted box may have, mm; a larger one read
/// from a file draws nothing, as an out-of-bounds margin does.
pub const MAX_INVERTED_BOX_MM: f64 = 1000.0;

/// A saved knockout box's size, mm, along the string's own axes: `width`
/// along the line, `height` across it (#4585).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvertedBox {
    pub width: f64,
    pub height: f64,
}

impl InvertedBox {
    /// Whether the box can be drawn: both sides finite, above 0 and at most
    /// [`MAX_INVERTED_BOX_MM`].
    pub fn is_usable(&self) -> bool {
        let side = |mm: f64| mm > 0.0 && mm <= MAX_INVERTED_BOX_MM;
        side(self.width) && side(self.height)
    }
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

    /// Ask for `family`, trimmed; a blank one is the stroke font, which has
    /// one weight and slant, so bold and italic go with it.
    pub fn set_family(&mut self, family: &str) {
        let family = family.trim();
        self.font = (!family.is_empty()).then(|| family.to_string());
        if self.font.is_none() {
            self.bold = false;
            self.italic = false;
        }
    }

    /// The inverted box's margin for a text `size_mm` high, mm: the
    /// string's own when it is finite and 0 or more, else the default share.
    pub fn inverted_margin_mm(&self, size_mm: f64) -> f64 {
        self.inverted_margin
            .filter(|margin| margin.is_finite() && *margin >= 0.0)
            .unwrap_or(size_mm * INVERTED_MARGIN_EM)
    }

    /// Whether the string's own margin, if it sets one, can be drawn:
    /// finite, 0 or more and at most [`MAX_INVERTED_MARGIN_MM`].
    pub fn has_usable_margin(&self) -> bool {
        self.inverted_margin
            .is_none_or(|margin| (0.0..=MAX_INVERTED_MARGIN_MM).contains(&margin))
    }

    /// Whether the string's saved box, if it sets one, can be drawn
    /// ([`InvertedBox::is_usable`]).
    pub fn has_usable_box(&self) -> bool {
        self.inverted_box.is_none_or(|saved| saved.is_usable())
    }

    /// How far an inverted string's knockout may reach past its text on any
    /// side, mm, for a text `size_mm` high: its margin, or its saved box's
    /// longer side when it sets one, which bounds the box however the text
    /// sits in it. 0 for a string not inverted.
    pub fn knockout_reach_mm(&self, size_mm: f64) -> f64 {
        if !self.inverted {
            return 0.0;
        }
        let margin = self.inverted_margin_mm(size_mm);
        (self.inverted_box).map_or(margin, |saved| margin.max(saved.width.max(saved.height)))
    }
}

/// How a footprint's free text is written (#4582): a text drawing of the
/// footprint's own, not its designator or comment. Its face and inversion
/// are the same keys, with the same meaning, as a board string's; its own
/// mirror is a board string's `mirrored` (#4503), read against the
/// footprint's side. Each key is written only when set, so a text that
/// sets none keeps its bytes and is stroke text, not inverted, mirrored
/// when its footprint sits on the bottom side.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FreeTextStyle {
    #[serde(flatten)]
    pub face: BoardTextFace,
    /// Whether the text reads mirrored whatever its footprint's side; None
    /// follows the side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<bool>,
    /// Derived, never saved: the glyphs of `face`'s family, drawn as a
    /// board string's are. Not compared.
    #[serde(skip)]
    pub drawn_glyphs: Option<std::sync::Arc<DrawnGlyphs>>,
}

impl PartialEq for FreeTextStyle {
    fn eq(&self, other: &Self) -> bool {
        // Destructured so a new field fails to build until it is compared
        // (or, like the derived glyphs, said to be left out).
        let FreeTextStyle {
            face,
            mirrored,
            drawn_glyphs: _,
        } = self;
        *face == other.face && *mirrored == other.mirrored
    }
}

impl FreeTextStyle {
    /// Whether nothing is set: the text writes no key.
    pub fn is_default(&self) -> bool {
        self.face.is_default() && self.mirrored.is_none()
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
        Self::of_parts(&text.text, &text.face, board_text_size_mm(text.font_size))
    }

    /// What a footprint's designator or comment `property` is drawn from;
    /// None for stroke text.
    pub fn of_property(property: &crate::property::PcbProperty) -> Option<Self> {
        let size_mm = property
            .font_size
            .map_or(crate::pcb::PCB_DEFAULT_TEXT_SIZE_MM, board_text_size_mm);
        Self::of_parts(&property.value, &property.face, size_mm)
    }

    /// What a footprint's free text `graphic` is drawn from (#4582): the
    /// same as the board string it draws as; None for stroke text.
    pub fn of_free_text(graphic: &crate::pcb::FpGraphic) -> Option<Self> {
        let size_mm = board_text_size_mm(graphic.font_size);
        Self::of_parts(&graphic.text, &graphic.text_style.face, size_mm)
    }

    fn of_parts(content: &str, face: &BoardTextFace, size_mm: f64) -> Option<Self> {
        let family = face.family()?;
        Some(Self {
            content: content.to_owned(),
            family: family.to_owned(),
            bold: face.bold,
            italic: face.italic,
            size_mm,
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

/// The face file a string's glyphs were drawn from: the project font file
/// (named by its content hash) and the face's index in it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceRef {
    pub file: String,
    pub index: u32,
}

/// Why a string in a TrueType family has no glyphs and is drawn in the
/// stroke font.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlyphMiss {
    /// The family is not in the project's fonts.
    NotInProject,
    /// Its font file could not be drawn from; the reason, as said.
    Unreadable(String),
    /// The string is past the bounds a string's glyphs may take.
    TooComplex,
    /// The project's fonts are still being read.
    FontsLoading,
    /// Its face lacks these characters of the string, the first
    /// [`MAX_NAMED_MISSING_CHARS`] distinct ones and one more when there
    /// are others.
    MissingCharacters(Vec<char>),
}

/// The most characters a face lacks that a message names.
pub const MAX_NAMED_MISSING_CHARS: usize = 8;

/// `chars` as a message names them: each with its code point, a character
/// that would not show as the code point alone, and "..." past
/// [`MAX_NAMED_MISSING_CHARS`].
pub fn named_characters(chars: &[char]) -> String {
    let mut named: Vec<String> = (chars.iter().take(MAX_NAMED_MISSING_CHARS))
        .map(|&c| {
            let code = u32::from(c);
            if c.is_control() || c.is_whitespace() {
                format!("U+{code:04X}")
            } else {
                format!("'{c}' (U+{code:04X})")
            }
        })
        .collect();
    if chars.len() > MAX_NAMED_MISSING_CHARS {
        named.push("...".into());
    }
    named.join(", ")
}

/// Derived, never saved: a string's glyphs as its TrueType face draws
/// them, or why it has none, filled by `update` and by `signex-batch`
/// (#4383; [`crate::pcb::BoardText::drawn_glyphs`]).
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnGlyphs {
    pub drawn_for: GlyphSource,
    pub regions: Vec<GlyphRegion>,
    /// The line's advance from its first glyph's origin to past its last,
    /// mm: the span an inverted box covers along the line.
    pub width_mm: f64,
    /// The face the glyphs came from; None when they were not drawn.
    pub drawn_from: Option<FaceRef>,
    /// Why no glyphs were drawn; None when they were.
    pub miss: Option<GlyphMiss>,
}

impl DrawnGlyphs {
    /// No glyphs for `source`, because of `miss`.
    pub fn missed(source: GlyphSource, miss: GlyphMiss) -> Self {
        Self {
            drawn_for: source,
            regions: Vec::new(),
            width_mm: 0.0,
            drawn_from: None,
            miss: Some(miss),
        }
    }
}

impl crate::pcb::PcbBoard {
    /// Whether the strings, the footprints' designators and comments and
    /// their free texts (#4582) of `other` carry the same derived glyphs,
    /// text for text. `==` leaves them out
    /// ([`crate::pcb::BoardText::drawn_glyphs`],
    /// [`crate::property::PcbProperty::drawn_glyphs`],
    /// [`FreeTextStyle::drawn_glyphs`]), so a cache of what was worked out
    /// from a board's copper asks this too (#4383).
    pub fn has_same_drawn_glyphs(&self, other: &Self) -> bool {
        type Slot = Option<std::sync::Arc<DrawnGlyphs>>;
        fn strings(board: &crate::pcb::PcbBoard) -> impl Iterator<Item = &Slot> {
            board.texts.iter().map(|text| &text.drawn_glyphs)
        }
        fn properties(board: &crate::pcb::PcbBoard) -> impl Iterator<Item = &Slot> {
            (board.footprints.iter())
                .flat_map(|footprint| footprint.properties.iter().map(|p| &p.drawn_glyphs))
        }
        fn free_texts(board: &crate::pcb::PcbBoard) -> impl Iterator<Item = &Slot> {
            (board.footprints.iter()).flat_map(|footprint| {
                (footprint.graphics.iter()).map(|graphic| &graphic.text_style.drawn_glyphs)
            })
        }
        strings(self).eq(strings(other))
            && properties(self).eq(properties(other))
            && free_texts(self).eq(free_texts(other))
    }
}

#[cfg(test)]
#[path = "pcb_text_face_tests.rs"]
mod tests;
