//! Bundled Roboto + Iosevka faces for PDF export: style mapping, the
//! `/F1`-`/F6` content-stream aliases, and TTF-metric text measurement.
//!
//! The faces are embedded in the PDF as Type0 fonts by `embed.rs`.

use std::sync::OnceLock;
use ttf_parser::Face;

use crate::template::FontStyle;

// Embed font bytes at compile time
const ROBOTO_REGULAR: &[u8] = include_bytes!("../../../signex-app/assets/fonts/Roboto-Regular.ttf");
const ROBOTO_BOLD: &[u8] = include_bytes!("../../../signex-app/assets/fonts/Roboto-Bold.ttf");
const IOSEVKA_REGULAR: &[u8] =
    include_bytes!("../../../signex-app/assets/fonts/Iosevka-Regular.ttf");
const IOSEVKA_BOLD: &[u8] = include_bytes!("../../../signex-app/assets/fonts/Iosevka-Bold.ttf");
const IOSEVKA_ITALIC: &[u8] = include_bytes!("../../../signex-app/assets/fonts/Iosevka-Italic.ttf");
const IOSEVKA_BOLD_ITALIC: &[u8] =
    include_bytes!("../../../signex-app/assets/fonts/Iosevka-BoldItalic.ttf");

/// Faces of [`PdfFont::ALL`] whose refs are always reserved after the
/// content streams. The faces after them (the italic cuts, #4394) get refs
/// only when used, numbered after every other object but the images, so a
/// document without them keeps its object numbers.
pub(super) const RESERVED_FACES: usize = 4;

/// Embedded font variants, backed by TTF bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PdfFont {
    RobotoRegular,
    RobotoBold,
    IosevkaRegular,
    IosevkaBold,
    /// The italic cuts draw italic schematic text (#4394).
    IosevkaItalic,
    IosevkaBoldItalic,
}

impl PdfFont {
    /// Every variant of the enum — handy for allocating refs / emitting
    /// the /Font resources dict without duplicating the match list.
    pub const ALL: [PdfFont; 6] = [
        PdfFont::RobotoRegular,
        PdfFont::RobotoBold,
        PdfFont::IosevkaRegular,
        PdfFont::IosevkaBold,
        PdfFont::IosevkaItalic,
        PdfFont::IosevkaBoldItalic,
    ];

    /// Map template FontStyle to the appropriate font.
    /// Normal → Roboto, Bold → Roboto Bold, Italic/BoldItalic → Iosevka.
    pub fn for_style(style: FontStyle) -> Self {
        match style {
            FontStyle::Normal => PdfFont::RobotoRegular,
            FontStyle::Bold => PdfFont::RobotoBold,
            FontStyle::Italic => PdfFont::IosevkaRegular, // Iosevka for italic text
            FontStyle::BoldItalic => PdfFont::IosevkaBold,
        }
    }

    /// Whether this is a bold cut.
    pub fn is_bold(&self) -> bool {
        matches!(
            self,
            PdfFont::RobotoBold | PdfFont::IosevkaBold | PdfFont::IosevkaBoldItalic
        )
    }

    /// Short alias used inside content streams (`/F1 9 Tf ...`). Matches the
    /// keys emitted in the page's /Font resources dict.
    pub fn alias(&self) -> &'static str {
        match self {
            PdfFont::RobotoRegular => "F1",
            PdfFont::RobotoBold => "F2",
            PdfFont::IosevkaRegular => "F3",
            PdfFont::IosevkaBold => "F4",
            PdfFont::IosevkaItalic => "F5",
            PdfFont::IosevkaBoldItalic => "F6",
        }
    }

    /// PostScript base name for this font (used in /BaseFont). Matches the
    /// embedded TTF.
    pub fn base_name(&self) -> &'static str {
        match self {
            PdfFont::RobotoRegular => "Roboto",
            PdfFont::RobotoBold => "Roboto-Bold",
            PdfFont::IosevkaRegular => "Iosevka",
            PdfFont::IosevkaBold => "Iosevka-Bold",
            PdfFont::IosevkaItalic => "Iosevka-Italic",
            PdfFont::IosevkaBoldItalic => "Iosevka-BoldItalic",
        }
    }

    /// Retrieve the embedded TTF bytes for this font.
    pub fn font_bytes(&self) -> &'static [u8] {
        match self {
            PdfFont::RobotoRegular => ROBOTO_REGULAR,
            PdfFont::RobotoBold => ROBOTO_BOLD,
            PdfFont::IosevkaRegular => IOSEVKA_REGULAR,
            PdfFont::IosevkaBold => IOSEVKA_BOLD,
            PdfFont::IosevkaItalic => IOSEVKA_ITALIC,
            PdfFont::IosevkaBoldItalic => IOSEVKA_BOLD_ITALIC,
        }
    }

    /// The parsed TTF face for metadata (ascent, descent, bbox, etc.).
    ///
    /// Each embedded font is parsed once and shared; the bytes are
    /// `'static` and immutable, so the cache holds no document state.
    pub fn face(&self) -> Option<&'static Face<'static>> {
        static FACES: [OnceLock<Option<Face<'static>>>; 6] = [const { OnceLock::new() }; 6];
        let slot = match self {
            PdfFont::RobotoRegular => 0,
            PdfFont::RobotoBold => 1,
            PdfFont::IosevkaRegular => 2,
            PdfFont::IosevkaBold => 3,
            PdfFont::IosevkaItalic => 4,
            PdfFont::IosevkaBoldItalic => 5,
        };
        FACES[slot]
            .get_or_init(|| Face::parse(self.font_bytes(), 0).ok())
            .as_ref()
    }
}

/// Resolve alias (`F1`..`F6`) to PdfFont.
pub fn font_for_alias(alias: &str) -> PdfFont {
    match alias {
        "F1" => PdfFont::RobotoRegular,
        "F2" => PdfFont::RobotoBold,
        "F3" => PdfFont::IosevkaRegular,
        "F4" => PdfFont::IosevkaBold,
        "F5" => PdfFont::IosevkaItalic,
        "F6" => PdfFont::IosevkaBoldItalic,
        _ => PdfFont::RobotoRegular,
    }
}

/// Choose the most suitable alias for the given text.
/// Keeps the preferred alias when glyph coverage is full.
pub fn best_alias_for_text(preferred_alias: &str, text: &str) -> &'static str {
    let preferred = font_for_alias(preferred_alias);
    if glyph_coverage(preferred, text) >= 1.0 {
        return preferred.alias();
    }

    let mut best = preferred;
    let mut best_cov = glyph_coverage(preferred, text);
    // A face of the asked weight is tried before the others, so
    // bold text missing a glyph in one bold cut prints in the other bold cut
    // rather than a regular one (#4403 review). On equal coverage the
    // earlier face wins, so the order is the preference.
    let same_style = |f: &PdfFont| f.is_bold() == preferred.is_bold();
    let ordered = (fallback_faces().iter().filter(|f| same_style(f)))
        .chain(fallback_faces().iter().filter(|f| !same_style(f)));
    for candidate in ordered {
        let candidate = *candidate;
        let cov = glyph_coverage(candidate, text);
        if cov > best_cov {
            best_cov = cov;
            best = candidate;
        }
    }

    best.alias()
}

/// The faces [`best_alias_for_text`] may fall back to: the reserved ones
/// only. An italic cut is used only when a text asks for it, so text with no
/// italic never takes one (#4394).
fn fallback_faces() -> &'static [PdfFont] {
    &PdfFont::ALL[..RESERVED_FACES]
}

/// Replace control whitespace (newline, CR, tab) with a space. Everything else
/// is kept: the embedded Type0 fonts carry real Unicode glyphs.
pub fn normalize_pdf_text(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if matches!(ch, '\n' | '\r' | '\t') {
                ' '
            } else {
                ch
            }
        })
        .collect()
}

/// Approximate text advance using embedded TTF metrics at the given size.
pub fn text_advance_pt(alias: &str, text: &str, size_pt: f32) -> f32 {
    match font_for_alias(alias).face() {
        Some(face) => face_advance_pt(face, text, size_pt),
        None => size_pt.max(1.0) * text.chars().count() as f32 * 0.5,
    }
}

/// [`text_advance_pt`] in `face`, a bundled or a project one (#4410).
pub(crate) fn face_advance_pt(face: &Face<'_>, text: &str, size_pt: f32) -> f32 {
    let upm = face.units_per_em() as f32;
    if upm <= 0.0 {
        return size_pt.max(1.0) * text.chars().count() as f32 * 0.5;
    }

    let scale = size_pt.max(1.0) / upm;
    let mut advance = 0.0_f32;
    for ch in text.chars() {
        // A character the face lacks is drawn as `.notdef` (glyph 0), so
        // measure that glyph's real advance, matching the PDF's /W array.
        let gid = face.glyph_index(ch).unwrap_or(ttf_parser::GlyphId(0));
        advance += face
            .glyph_hor_advance(gid)
            .map(|v| v as f32 * scale)
            .unwrap_or(upm * scale * 0.5);
    }
    advance
}

fn glyph_coverage(font: PdfFont, text: &str) -> f32 {
    font.face().map_or(0.0, |face| face_coverage(face, text))
}

/// The share of `text`'s printing characters `face` has a glyph for.
pub(crate) fn face_coverage(face: &Face<'_>, text: &str) -> f32 {
    let mut total = 0usize;
    let mut ok = 0usize;
    for ch in text.chars() {
        if ch.is_control() {
            continue;
        }
        total += 1;
        if face.glyph_index(ch).is_some() {
            ok += 1;
        }
    }

    if total == 0 {
        1.0
    } else {
        ok as f32 / total as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_style_maps_to_embedded_variants() {
        assert_eq!(
            PdfFont::for_style(FontStyle::Normal),
            PdfFont::RobotoRegular
        );
        assert_eq!(PdfFont::for_style(FontStyle::Bold), PdfFont::RobotoBold);
        assert_eq!(
            PdfFont::for_style(FontStyle::Italic),
            PdfFont::IosevkaRegular
        );
        assert_eq!(
            PdfFont::for_style(FontStyle::BoldItalic),
            PdfFont::IosevkaBold
        );
    }

    #[test]
    fn base_names_correct() {
        assert_eq!(PdfFont::RobotoRegular.base_name(), "Roboto");
        assert_eq!(PdfFont::RobotoBold.base_name(), "Roboto-Bold");
        assert_eq!(PdfFont::IosevkaRegular.base_name(), "Iosevka");
        assert_eq!(PdfFont::IosevkaBold.base_name(), "Iosevka-Bold");
        assert_eq!(PdfFont::IosevkaItalic.base_name(), "Iosevka-Italic");
        assert_eq!(PdfFont::IosevkaBoldItalic.base_name(), "Iosevka-BoldItalic");
    }

    /// #4394 — the glyph fallback never picks an italic cut, so a document
    /// with no italic text keeps its faces and bytes.
    #[test]
    fn the_glyph_fallback_never_selects_an_italic_face() {
        let italic = [PdfFont::IosevkaItalic, PdfFont::IosevkaBoldItalic];
        // The bundled italic cuts cover the same characters as the upright
        // ones, so no text tells the two loops apart: pin the candidates.
        assert_eq!(
            fallback_faces(),
            [
                PdfFont::RobotoRegular,
                PdfFont::RobotoBold,
                PdfFont::IosevkaRegular,
                PdfFont::IosevkaBold,
            ]
        );
        // Every character an italic cut draws, plus some no face has.
        let chars = (0..=0x2_FFFF_u32)
            .filter_map(char::from_u32)
            .filter(|&c| {
                italic
                    .iter()
                    .any(|f| f.face().is_some_and(|face| face.glyph_index(c).is_some()))
            })
            .chain(['漢', '\u{1F600}']);
        for c in chars {
            let text = format!("A{c}");
            for preferred in ["F1", "F2", "F3", "F4"] {
                let chosen = best_alias_for_text(preferred, &text);
                assert!(
                    !matches!(chosen, "F5" | "F6"),
                    "{preferred} {text:?} fell back to {chosen}"
                );
            }
        }
    }

    /// #4403 review: bold text missing a glyph in its bold cut falls back to
    /// the other bold cut, not to an upright face that also has it.
    #[test]
    fn a_bold_text_falls_back_to_the_other_bold_cut() {
        let arrow = char::from_u32(0x2192).unwrap();
        let delta = char::from_u32(0x0394).unwrap();
        let arrow_text = format!("VIN {arrow} VOUT");
        let delta_text = format!("{delta}V");
        for (asked, text) in [("F2", &arrow_text), ("F4", &delta_text)] {
            let face = font_for_alias(asked);
            let full = |f: PdfFont| glyph_coverage(f, text) >= 1.0;
            assert!(!full(face), "{asked} lacks a glyph of {text:?}");
            let other = if asked == "F2" {
                PdfFont::IosevkaBold
            } else {
                PdfFont::RobotoBold
            };
            assert!(full(other), "{other:?} draws {text:?}");
            assert_eq!(best_alias_for_text(asked, text), other.alias(), "{text:?}");
        }
    }

    #[test]
    fn aliases_round_trip() {
        for font in PdfFont::ALL {
            assert_eq!(font_for_alias(font.alias()), font);
        }
        assert_eq!(PdfFont::RobotoRegular.alias(), "F1");
        assert_eq!(PdfFont::IosevkaBold.alias(), "F4");
    }

    #[test]
    fn normalize_keeps_unicode_and_flattens_whitespace() {
        assert_eq!(normalize_pdf_text("10µF\n±5%\tÖ"), "10µF ±5% Ö");
    }

    #[test]
    fn font_bytes_embedded() {
        assert!(!ROBOTO_REGULAR.is_empty());
        assert!(!ROBOTO_BOLD.is_empty());
        assert!(!IOSEVKA_REGULAR.is_empty());
        assert!(!IOSEVKA_BOLD.is_empty());
        assert!(!IOSEVKA_ITALIC.is_empty());
        assert!(!IOSEVKA_BOLD_ITALIC.is_empty());
    }

    #[test]
    fn fonts_parse_successfully() {
        assert!(PdfFont::RobotoRegular.face().is_some());
        assert!(PdfFont::RobotoBold.face().is_some());
        assert!(PdfFont::IosevkaRegular.face().is_some());
        assert!(PdfFont::IosevkaBold.face().is_some());
        assert!(PdfFont::IosevkaItalic.face().is_some());
        assert!(PdfFont::IosevkaBoldItalic.face().is_some());
    }

    #[test]
    fn all_fonts_have_metrics() {
        // Verify each font can be parsed and has valid metrics
        for font in &[
            PdfFont::RobotoRegular,
            PdfFont::RobotoBold,
            PdfFont::IosevkaRegular,
            PdfFont::IosevkaBold,
        ] {
            let face = font
                .face()
                .unwrap_or_else(|| panic!("Font {:?} should parse", font));
            assert!(face.units_per_em() > 0, "Font {:?} should have UPM", font);
            assert!(
                face.ascender() > face.descender(),
                "Font {:?} ascender should be > descender",
                font
            );
        }
    }
}
