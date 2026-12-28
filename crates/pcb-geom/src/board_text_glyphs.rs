//! Which board strings owe their TrueType glyphs, and the glyphs of those
//! whose face is at hand (#4383). The app and the batch tool both run this
//! on a board before it is drawn, checked or written; the faces' bytes come
//! from the caller, nothing here reads a file. Rules: `docs/PCB_TOOLS.md`,
//! "Board text fonts".

use std::collections::BTreeSet;
use std::sync::Arc;

use signex_types::pcb::PcbBoard;
use signex_types::pcb_text_face::{DrawnGlyphs, GlyphSource};
use uuid::Uuid;

use crate::truetype_glyphs::{
    GlyphFault, MAX_BOARD_GLYPH_POINTS, MAX_GLYPH_POINTS, draw_glyphs_within,
};

/// The face a string's glyphs are drawn from: its family, case and outer
/// spaces ignored, and its weight and slant.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceWanted {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
}

impl FaceWanted {
    /// The face `source` is drawn from.
    pub fn of(source: &GlyphSource) -> Self {
        Self {
            family: source.family.trim().to_lowercase(),
            bold: source.bold,
            italic: source.italic,
        }
    }
}

/// One face file's bytes and the index of the face to use in it, checked
/// once to be a font this build reads.
#[derive(Debug, Clone)]
pub struct FaceBytes {
    bytes: Arc<[u8]>,
    index: u32,
    bold: bool,
    italic: bool,
}

impl FaceBytes {
    /// The face at `index` of `bytes`, if they hold one this build reads.
    pub fn checked(bytes: Arc<[u8]>, index: u32) -> Result<Self, GlyphFault> {
        let face = ttf_parser::Face::parse(&bytes, index).map_err(|_| GlyphFault::NotAFont)?;
        crate::glyph_parts::Glyphs::of(&face).ok_or(GlyphFault::NotTrueType)?;
        let (bold, italic) = (face.is_bold(), face.is_italic() || face.is_oblique());
        Ok(Self {
            bytes,
            index,
            bold,
            italic,
        })
    }

    /// Whether the face says it is bold.
    pub fn is_bold(&self) -> bool {
        self.bold
    }

    /// Whether the face says it is italic or oblique.
    pub fn is_italic(&self) -> bool {
        self.italic
    }
}

/// What the caller knows of a face.
#[derive(Debug, Clone, Copy)]
pub enum FaceLookup<'a> {
    /// Its bytes are at hand.
    Ready(&'a FaceBytes),
    /// It was looked for and is not there: the string is drawn in the
    /// stroke font.
    Missing,
    /// Not looked for yet.
    Unknown,
}

/// The glyph work a board owes.
#[derive(Debug, Default)]
pub struct GlyphWork {
    /// New derived glyphs per string, for `BoardEngine::set_drawn_glyphs`:
    /// None drops glyphs that no longer apply.
    pub updates: Vec<(Uuid, Option<Arc<DrawnGlyphs>>)>,
    /// Faces to look for before the strings that need them can be drawn.
    pub wanted: BTreeSet<FaceWanted>,
    /// Strings whose face is at hand but drew no glyphs.
    pub faults: Vec<(Uuid, GlyphFault)>,
    /// Faces looked for and not there: their strings draw in the stroke
    /// font.
    pub missing: BTreeSet<FaceWanted>,
}

/// The glyph work of `board`, with `face` saying what is known of each
/// face. A string whose glyphs are current is left alone, so running this
/// again on an unchanged board finds nothing to do.
pub fn glyph_work<'a>(board: &PcbBoard, face: impl Fn(&FaceWanted) -> FaceLookup<'a>) -> GlyphWork {
    let mut work = GlyphWork::default();
    // One pass's glyph work is bounded for the whole board, not per string.
    let mut points_left = MAX_BOARD_GLYPH_POINTS;
    for text in &board.texts {
        let Some(source) = GlyphSource::of(text) else {
            if text.drawn_glyphs.is_some() {
                work.updates.push((text.uuid, None));
            }
            continue;
        };
        if text.glyphs().is_some() {
            continue;
        }
        let wanted = FaceWanted::of(&source);
        let drawn = match face(&wanted) {
            FaceLookup::Unknown => {
                work.wanted.insert(wanted);
                continue;
            }
            FaceLookup::Missing => {
                work.missing.insert(wanted);
                None
            }
            // The budget spent, the strings left are not walked at all.
            FaceLookup::Ready(_) if points_left == 0 => {
                work.faults.push((text.uuid, GlyphFault::TooComplex));
                None
            }
            FaceLookup::Ready(bytes) => {
                match draw_glyphs_within(&bytes.bytes, bytes.index, source, points_left) {
                    Ok((glyphs, points)) => {
                        points_left = points_left.saturating_sub(points);
                        Some(Arc::new(glyphs))
                    }
                    // A refused string may have walked up to its bound: it
                    // is charged the whole of it.
                    Err(fault) => {
                        points_left = points_left.saturating_sub(MAX_GLYPH_POINTS);
                        work.faults.push((text.uuid, fault));
                        None
                    }
                }
            }
        };
        if drawn.is_some() || text.drawn_glyphs.is_some() {
            work.updates.push((text.uuid, drawn));
        }
    }
    work
}

/// The face of `faces` (one family's) a `wanted` string is drawn in: the
/// one of its weight and slant, else the regular one, else the first.
pub fn pick_face<'a>(faces: &[&'a FaceBytes], wanted: &FaceWanted) -> Option<&'a FaceBytes> {
    let styled = |bold: bool, italic: bool| {
        (faces.iter()).find(|face| face.is_bold() == bold && face.is_italic() == italic)
    };
    styled(wanted.bold, wanted.italic)
        .or_else(|| styled(false, false))
        .or(faces.first())
        .copied()
}

/// Put `updates` (from [`glyph_work`]) on `board`'s strings; an update for
/// a string not on the board is dropped. Whether any string changed.
pub fn put_glyphs(board: &mut PcbBoard, updates: Vec<(Uuid, Option<Arc<DrawnGlyphs>>)>) -> bool {
    let mut changed = false;
    for (id, drawn) in updates {
        let Some(text) = board.texts.iter_mut().find(|t| t.uuid == id) else {
            continue;
        };
        if text.drawn_glyphs.as_deref() != drawn.as_deref() {
            text.drawn_glyphs = drawn;
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
#[path = "board_text_glyphs_tests.rs"]
mod tests;
