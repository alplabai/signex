//! Which board strings owe their TrueType glyphs, and the glyphs of those
//! whose face is at hand (#4383). The app and the batch tool both run this
//! on a board before it is drawn, checked or written; the faces' bytes come
//! from the caller, nothing here reads a file. Rules: `docs/PCB_TOOLS.md`,
//! "Fonts and inverted strings".

use std::collections::BTreeSet;
use std::sync::Arc;

use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::pcb_text_face::{DrawnGlyphs, FaceRef, GlyphMiss, GlyphSource};
use ttf_parser::Face;
use uuid::Uuid;

use crate::glyph_parts::FaceOutlines;
use crate::text::{BoardTextField, property_index};
use crate::truetype_glyphs::{
    GlyphFault, MAX_BOARD_GLYPH_POINTS, MAX_GLYPH_POINTS, draw_glyphs_within, glyph_charge,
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

/// One face of a font file and the bytes it is read from, checked once to
/// be a font this build reads.
#[derive(Debug, Clone)]
pub struct FaceBytes {
    id: FaceRef,
    bytes: Arc<Vec<u8>>,
    bold: bool,
    italic: bool,
    /// The OS/2 weight class (400 regular, 700 bold).
    weight: u16,
    /// Its outlines, read once with the face (#4497), or why it is not
    /// drawn from: no outlines that are (TrueType or CFF ones), or CFF
    /// tables past the bounds.
    outlines: Result<FaceOutlines, GlyphFault>,
}

impl FaceBytes {
    /// The face at `index` of `bytes`, the font file `file`, if they hold
    /// one this build draws from. The bytes are shared, not copied.
    pub fn checked(file: &str, bytes: Arc<Vec<u8>>, index: u32) -> Result<Self, GlyphFault> {
        let face = Self::read(file, bytes, index)?;
        if let Err(fault) = &face.outlines {
            return Err(fault.clone());
        }
        Ok(face)
    }

    /// The face at `index` of `bytes`, with outlines it is drawn from or
    /// not: a project's list keeps one without, so that a string asking for
    /// it is told why ([`GlyphFault::NoOutlines`], [`GlyphFault::Cff2Outlines`])
    /// and not that it is missing.
    pub(crate) fn read(file: &str, bytes: Arc<Vec<u8>>, index: u32) -> Result<Self, GlyphFault> {
        let face = crate::font_face::parse_face(&bytes, index).ok_or(GlyphFault::NotAFont)?;
        let outlines = FaceOutlines::read(&face);
        let (bold, italic) = (face.is_bold(), face.is_italic() || face.is_oblique());
        let weight = face.weight().to_number();
        let id = FaceRef {
            file: file.to_string(),
            index,
        };
        Ok(Self {
            id,
            bytes,
            bold,
            italic,
            weight,
            outlines,
        })
    }

    /// Which file and face this is.
    pub fn id(&self) -> &FaceRef {
        &self.id
    }

    /// Whether the face says it is bold.
    pub fn is_bold(&self) -> bool {
        self.bold
    }

    /// Whether the face says it is italic or oblique.
    pub fn is_italic(&self) -> bool {
        self.italic
    }

    /// Whether it has TrueType outlines, the only ones a schematic export
    /// embeds (#4410); board strings also draw from CFF ones (#4497).
    pub fn is_truetype(&self) -> bool {
        self.outlines.as_ref().is_ok_and(FaceOutlines::is_truetype)
    }

    /// The bytes of the whole font file, shared; the face is at
    /// `self.id().index` of them.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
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
    /// Not looked for yet: the project's fonts are still being read.
    Unknown,
}

/// A text whose glyphs the board owes: a board string, a footprint's
/// designator or comment, or a footprint's free text (#4582).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GlyphTarget {
    Text(Uuid),
    Footprint {
        footprint: Uuid,
        field: BoardTextField,
    },
    /// The text drawing at `graphic` in the footprint's `graphics`.
    FreeText {
        footprint: Uuid,
        graphic: usize,
    },
}

impl GlyphTarget {
    /// The family `board` names for this text; None when the text is gone
    /// or in the stroke font.
    pub fn family(self, board: &PcbBoard) -> Option<&str> {
        match self {
            GlyphTarget::Text(id) => board.texts.iter().find(|t| t.uuid == id)?.face.family(),
            GlyphTarget::Footprint { footprint, field } => {
                let fp = board.footprints.iter().find(|f| f.uuid == footprint)?;
                fp.properties[property_index(fp, field)?].face.family()
            }
            GlyphTarget::FreeText { footprint, graphic } => {
                let fp = board.footprints.iter().find(|f| f.uuid == footprint)?;
                fp.graphics.get(graphic)?.text_style.face.family()
            }
        }
    }

    /// How a note names this text: a string's id, a footprint's designator
    /// and the field (`R1 designator`), or the footprint's designator and
    /// the free text's place among its drawings (`J5 text 3`).
    pub fn label(self, board: &PcbBoard) -> String {
        let reference = |footprint: Uuid| {
            (board.footprints.iter())
                .find(|f| f.uuid == footprint)
                .map_or_else(|| footprint.to_string(), |f| f.reference.clone())
        };
        match self {
            GlyphTarget::Text(id) => id.to_string(),
            GlyphTarget::Footprint { footprint, field } => {
                format!("{} {}", reference(footprint), field.id())
            }
            GlyphTarget::FreeText { footprint, graphic } => {
                format!("{} text {}", reference(footprint), graphic + 1)
            }
        }
    }
}

/// The glyph work a board owes.
#[derive(Debug, Default)]
pub struct GlyphWork {
    /// New derived glyphs per text, for `BoardEngine::set_drawn_glyphs`:
    /// None drops glyphs that no longer apply.
    pub updates: Vec<(GlyphTarget, Option<Arc<DrawnGlyphs>>)>,
    /// Faces to look for before the texts that need them can be drawn.
    pub wanted: BTreeSet<FaceWanted>,
    /// Texts whose face is at hand but drew no glyphs.
    pub faults: Vec<(GlyphTarget, GlyphFault)>,
    /// Faces looked for and not there: their texts draw in the stroke
    /// font.
    pub missing: BTreeSet<FaceWanted>,
    /// The pass's point budget ran out before every text was drawn: the
    /// rest are owed to the next pass. Not a fault, and nothing is said.
    pub deferred: bool,
}

/// The glyph work of `board`, with `face` saying what is known of each
/// face: its strings, then each footprint's shown designator and comment.
/// Every text's face is looked up on every pass, so glyphs drawn from a
/// face the project no longer holds are dropped; a text whose glyphs, or
/// refusal, came from the face found now is left alone, so running this
/// again on an unchanged board finds nothing to do.
pub fn glyph_work<'a>(board: &PcbBoard, face: impl Fn(&FaceWanted) -> FaceLookup<'a>) -> GlyphWork {
    glyph_work_parsing(board, face, &mut ParsedFaces::default())
}

/// The faces a pass of [`glyph_work`], or all the passes of
/// [`fill_glyphs`], have parsed (#4545), each once for all its strings.
/// Parsing a face reads its tables, and a CFF face's charset is scanned
/// then (one range per glyph at most), so a parse per string paid that
/// scan again for each.
#[derive(Default)]
struct ParsedFaces<'a> {
    /// Each face by its bytes and index, and its parse (`None`: the bytes
    /// did not parse, though they did when the face was read).
    faces: Vec<(*const u8, u32, Option<Face<'a>>)>,
}

impl<'a> ParsedFaces<'a> {
    /// `face` parsed, parsed now if it was not yet.
    fn of(&mut self, face: &'a FaceBytes) -> Option<&Face<'a>> {
        let (bytes, index) = (face.bytes.as_ptr(), face.id.index);
        let known = (self.faces.iter()).position(|(b, i, _)| *b == bytes && *i == index);
        let at = known.unwrap_or_else(|| {
            let parsed = crate::font_face::parse_face(&face.bytes, index);
            self.faces.push((bytes, index, parsed));
            self.faces.len() - 1
        });
        self.faces[at].2.as_ref()
    }

    /// How many faces were parsed.
    #[cfg(test)]
    fn parsed(&self) -> usize {
        self.faces.len()
    }
}

/// [`glyph_work`] with the faces `parsed` already holds.
fn glyph_work_parsing<'a>(
    board: &PcbBoard,
    face: impl Fn(&FaceWanted) -> FaceLookup<'a>,
    parsed: &mut ParsedFaces<'a>,
) -> GlyphWork {
    let mut pass = Pass {
        work: GlyphWork::default(),
        // One pass's glyph work is bounded for the whole board, not per text.
        points_left: MAX_BOARD_GLYPH_POINTS,
        parsed,
    };
    for text in &board.texts {
        let owed = Owed {
            source: GlyphSource::of(text),
            drawn: text.drawn_glyphs.as_ref(),
        };
        pass.visit(GlyphTarget::Text(text.uuid), owed, &face);
    }
    for footprint in &board.footprints {
        for field in BoardTextField::ALL {
            let Some(index) = property_index(footprint, field) else {
                continue;
            };
            let property = &footprint.properties[index];
            // A hidden text is not drawn: its glyphs wait until it shows.
            if property.hidden {
                continue;
            }
            let owed = Owed {
                source: GlyphSource::of_property(property),
                drawn: property.drawn_glyphs.as_ref(),
            };
            let target = GlyphTarget::Footprint {
                footprint: footprint.uuid,
                field,
            };
            pass.visit(target, owed, &face);
        }
        for (target, owed) in free_text_owed(footprint) {
            pass.visit(target, owed, &face);
        }
    }
    pass.work
}

/// What each free text of `footprint` holds of its glyphs (#4582), as a
/// board string does.
fn free_text_owed(footprint: &Footprint) -> impl Iterator<Item = (GlyphTarget, Owed<'_>)> {
    let texts = (footprint.graphics.iter().enumerate()).filter(|(_, g)| g.graphic_type == "text");
    texts.map(move |(graphic, text)| {
        let target = GlyphTarget::FreeText {
            footprint: footprint.uuid,
            graphic,
        };
        let owed = Owed {
            source: GlyphSource::of_free_text(text),
            drawn: text.text_style.drawn_glyphs.as_ref(),
        };
        (target, owed)
    })
}

/// What one text holds of its glyphs.
struct Owed<'b> {
    /// What its glyphs are drawn from; None for stroke text.
    source: Option<GlyphSource>,
    /// The derived glyphs, or refusal, it holds, current or not.
    drawn: Option<&'b Arc<DrawnGlyphs>>,
}

impl Owed<'_> {
    /// Whether its glyphs, or its refusal, came from `face` for what it
    /// holds now: nothing to draw again.
    fn is_current(&self, source: &GlyphSource, face: &FaceBytes) -> bool {
        self.drawn.is_some_and(|drawn| {
            drawn.drawn_for == *source && drawn.drawn_from.as_ref() == Some(face.id())
        })
    }
}

struct Pass<'p, 'a> {
    work: GlyphWork,
    points_left: usize,
    parsed: &'p mut ParsedFaces<'a>,
}

impl<'a> Pass<'_, 'a> {
    fn visit(
        &mut self,
        target: GlyphTarget,
        owed: Owed<'_>,
        face: &impl Fn(&FaceWanted) -> FaceLookup<'a>,
    ) {
        let Some(source) = owed.source.clone() else {
            if owed.drawn.is_some() {
                self.work.updates.push((target, None));
            }
            return;
        };
        let wanted = FaceWanted::of(&source);
        let missed = |miss| Some(Arc::new(DrawnGlyphs::missed(source.clone(), miss)));
        let drawn = match face(&wanted) {
            FaceLookup::Unknown => {
                self.work.wanted.insert(wanted);
                missed(GlyphMiss::FontsLoading)
            }
            FaceLookup::Missing => {
                self.work.missing.insert(wanted);
                missed(GlyphMiss::NotInProject)
            }
            FaceLookup::Ready(bytes) if owed.is_current(&source, bytes) => return,
            FaceLookup::Ready(bytes) => {
                match draw_within(bytes, self.parsed, source.clone(), &mut self.points_left) {
                    Drawn::Glyphs(glyphs) => Some(glyphs),
                    Drawn::Owed => {
                        self.work.deferred = true;
                        // Glyphs left from another face or an older value
                        // go, so what is drawn meanwhile is the stroke text.
                        None
                    }
                    Drawn::Refused(fault) => {
                        let miss = match fault {
                            GlyphFault::TooComplex => GlyphMiss::TooComplex,
                            GlyphFault::MissingCharacters(ref chars) => {
                                GlyphMiss::MissingCharacters(chars.clone())
                            }
                            ref other => GlyphMiss::Unreadable(other.to_string()),
                        };
                        self.work.faults.push((target, fault));
                        // The refusal names its face: final until the text
                        // or the face changes, so it is not drawn, nor
                        // charged, again on every pass.
                        let mut refused = DrawnGlyphs::missed(source.clone(), miss);
                        refused.drawn_from = Some(bytes.id().clone());
                        Some(Arc::new(refused))
                    }
                }
            }
        };
        if drawn.as_deref() != owed.drawn.map(|d| &**d) {
            self.work.updates.push((target, drawn));
        }
    }
}

/// What drawing one text from its face gave.
enum Drawn {
    Glyphs(Arc<DrawnGlyphs>),
    /// The pass's budget is spent: drawn on the next pass.
    Owed,
    Refused(GlyphFault),
}

/// Draw `source` from `face` within the pass's `points_left`, charging
/// what it took; the face is parsed once per pass, in `parsed`.
fn draw_within<'a>(
    face: &'a FaceBytes,
    parsed: &mut ParsedFaces<'a>,
    source: GlyphSource,
    points_left: &mut usize,
) -> Drawn {
    // A face refused when it was read is not read again for each string.
    let outlines = match &face.outlines {
        Ok(outlines) => outlines,
        Err(fault) => return Drawn::Refused(fault.clone()),
    };
    if *points_left == 0 {
        return Drawn::Owed;
    }
    // Less left than one text may take: a text too complex for what is
    // left may still fit a whole budget, so it is owed, not refused.
    let short = *points_left < MAX_GLYPH_POINTS;
    let drawn = match parsed.of(face) {
        Some(parsed) => draw_glyphs_within(parsed, outlines, source, *points_left),
        None => Err(GlyphFault::NotAFont),
    };
    match drawn {
        Ok((mut glyphs, points)) => {
            *points_left = points_left.saturating_sub(points);
            glyphs.drawn_from = Some(face.id.clone());
            Drawn::Glyphs(Arc::new(glyphs))
        }
        // Charged as [`crate::draw_glyphs_counted`] charges it (#4581). Too
        // complex for a short budget, it takes all that is left.
        Err(fault) => {
            *points_left = points_left.saturating_sub(glyph_charge(&fault, *points_left));
            match fault {
                GlyphFault::TooComplex if short => Drawn::Owed,
                fault => Drawn::Refused(fault),
            }
        }
    }
}

/// The face of `faces` (one family's) a `wanted` string is drawn in. One
/// with outlines it is drawn from (TrueType or CFF) comes first; then one
/// of its slant, else an
/// upright one; then the weight nearest 400, or 700 for bold. Between two
/// as near, the lighter for plain and the heavier for bold; between faces
/// of one weight, a TrueType one before a CFF one, as before CFF outlines
/// were drawn (#4497 review), then the first of `faces`.
pub fn pick_face<'a>(faces: &[&'a FaceBytes], wanted: &FaceWanted) -> Option<&'a FaceBytes> {
    let target: u16 = if wanted.bold { 700 } else { 400 };
    (faces.iter().copied()).min_by_key(|face| {
        let slant = match (face.italic == wanted.italic, face.italic) {
            (true, _) => 0u8,
            (false, false) => 1,
            (false, true) => 2,
        };
        let side = if wanted.bold {
            u16::MAX - face.weight
        } else {
            face.weight
        };
        (
            face.outlines.is_err(),
            slant,
            face.weight.abs_diff(target),
            side,
            !face.is_truetype(),
        )
    })
}

/// Glyph passes [`fill_glyphs`] may take: each draws at least one string,
/// so a board with more strings than this keeps the rest undrawn.
pub const MAX_GLYPH_PASSES: usize = 64;

/// Give a board read from disk the glyphs the app's open boards get over
/// its updates: passes of [`glyph_work`] until none is owed, `each_pass`
/// seeing each one's result. Whether glyphs are still owed after
/// [`MAX_GLYPH_PASSES`].
pub fn fill_glyphs<'a>(
    board: &mut PcbBoard,
    face: impl Fn(&FaceWanted) -> FaceLookup<'a>,
    mut each_pass: impl FnMut(&PcbBoard, &GlyphWork),
) -> bool {
    let mut owed = false;
    // The faces outlive the passes: each is parsed once for all of them.
    let mut parsed = ParsedFaces::default();
    for _ in 0..MAX_GLYPH_PASSES {
        let work = glyph_work_parsing(board, &face, &mut parsed);
        each_pass(board, &work);
        owed = work.deferred;
        put_glyphs(board, work.updates);
        if !owed {
            break;
        }
    }
    owed
}

/// Put `updates` (from [`glyph_work`]) on `board`'s texts; an update for a
/// text not on the board is dropped. Whether any text changed.
pub fn put_glyphs(
    board: &mut PcbBoard,
    updates: Vec<(GlyphTarget, Option<Arc<DrawnGlyphs>>)>,
) -> bool {
    let mut changed = false;
    for (target, drawn) in updates {
        let Some(slot) = glyph_slot(board, target) else {
            continue;
        };
        if slot.as_deref() != drawn.as_deref() {
            *slot = drawn;
            changed = true;
        }
    }
    changed
}

/// Where `target`'s derived glyphs are kept on `board`.
fn glyph_slot(board: &mut PcbBoard, target: GlyphTarget) -> Option<&mut Option<Arc<DrawnGlyphs>>> {
    match target {
        GlyphTarget::Text(id) => {
            let text = board.texts.iter_mut().find(|t| t.uuid == id)?;
            Some(&mut text.drawn_glyphs)
        }
        GlyphTarget::Footprint { footprint, field } => {
            let fp = board.footprints.iter_mut().find(|f| f.uuid == footprint)?;
            let index = property_index(fp, field)?;
            Some(&mut fp.properties[index].drawn_glyphs)
        }
        GlyphTarget::FreeText { footprint, graphic } => {
            let fp = board.footprints.iter_mut().find(|f| f.uuid == footprint)?;
            let text = fp.graphics.get_mut(graphic)?;
            (text.graphic_type == "text").then_some(&mut text.text_style.drawn_glyphs)
        }
    }
}

#[cfg(test)]
#[path = "footprint_text_glyphs_tests.rs"]
mod footprint_tests;
#[cfg(test)]
#[path = "board_text_glyphs_tests.rs"]
mod tests;
