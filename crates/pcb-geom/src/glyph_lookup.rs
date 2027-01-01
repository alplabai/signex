//! A character's glyph in a face (#4535). A face with a Unicode character
//! map is read through it, as before. A symbol font has none: its Windows
//! symbol subtable (platform 3, encoding 0) keeps a character below U+0100
//! at U+F000 plus its code, which is where such a face is looked up on the
//! platform it is made for.

use ttf_parser::{Face, GlyphId, PlatformId};

/// Where a symbol font's characters start in its symbol subtable.
const SYMBOL_BASE: u32 = 0xF000;

/// The characters a symbol font can hold: those below U+0100.
const SYMBOL_CODES: u32 = 0x100;

/// The Windows encoding of a symbol subtable.
const WINDOWS_SYMBOL_ENCODING: u16 = 0;

/// `c`'s glyph in `face`: through its Unicode subtables when it has one,
/// else through its symbol subtable at U+F000 plus the code. `None` when
/// the face maps `c` to no glyph.
pub(crate) fn glyph_of(face: &Face<'_>, c: char) -> Option<GlyphId> {
    let subtables = face.tables().cmap?.subtables;
    if subtables.into_iter().any(|s| s.is_unicode()) {
        return face.glyph_index(c);
    }
    let code = u32::from(c);
    if code >= SYMBOL_CODES {
        return None;
    }
    (subtables.into_iter())
        .filter(|s| s.platform_id == PlatformId::Windows)
        .filter(|s| s.encoding_id == WINDOWS_SYMBOL_ENCODING)
        .find_map(|s| s.glyph_index(SYMBOL_BASE + code))
}

#[cfg(test)]
#[path = "glyph_lookup_tests.rs"]
mod tests;
