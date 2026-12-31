//! Type0 / CIDFontType2 font embedding.
//!
//! While content streams are generated, [`FontUsage`] hands out a compact CID
//! per distinct (glyph, character) pair per font (CID 0 is `.notdef`), so a
//! glyph shared by several characters (Roboto's OHM SIGN and GREEK CAPITAL
//! OMEGA) still maps back to the exact character through `/ToUnicode`. A
//! project face's subset (#4410) holds each glyph once, and a
//! `/CIDToGIDMap` takes its CIDs to them; a bundled face's CIDs address its
//! subset's glyphs directly (`/Identity`). After every page is built,
//! [`write_fonts`] emits for each used font a Type0 dict (`Identity-H`), a
//! `CIDFontType2` descendant with a `/W` array, a `/FontDescriptor`, a
//! subset `/FontFile2` stream holding only the used glyphs, and a
//! `/ToUnicode` CMap so text stays searchable.

use std::collections::{BTreeSet, HashMap, HashSet};

use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Finish, Name, Pdf, Rect, Ref, Str};
use ttf_parser::{Face, GlyphId};

use pcb_geom::FaceBytes;

use super::PdfError;
use super::font::{PdfFont, RESERVED_FACES, font_for_alias};
use super::subset::subset_truetype_at;
use crate::ProjectFaces;

/// PDF objects written per embedded font: Type0, CIDFont, descriptor,
/// FontFile2 stream, ToUnicode CMap.
pub(super) const REFS_PER_FONT: i32 = 5;

/// Where a font's glyphs come from: a bundled face, or a project face under
/// its alias (#4410). Cheap to clone: a project face's bytes are shared.
#[derive(Clone)]
enum FaceSource {
    Bundled(PdfFont),
    Project {
        alias: &'static str,
        face: FaceBytes,
    },
}

impl FaceSource {
    fn face(&self) -> Option<Face<'_>> {
        match self {
            Self::Bundled(font) => font.face().cloned(),
            Self::Project { face, .. } => crate::project_faces::parse(face),
        }
    }

    fn alias(&self) -> &'static str {
        match self {
            Self::Bundled(font) => font.alias(),
            Self::Project { alias, .. } => *alias,
        }
    }

    /// The font file's bytes and the face's index in them.
    fn bytes(&self) -> (&[u8], u32) {
        match self {
            Self::Bundled(font) => (font.font_bytes(), 0),
            Self::Project { face, .. } => (face.bytes(), face.id().index),
        }
    }

    /// The PostScript name the PDF names the font by.
    fn base_name(&self, face: &Face<'_>) -> String {
        match self {
            Self::Bundled(font) => font.base_name().to_string(),
            Self::Project { alias, .. } => {
                let fallback = crate::project_faces::fallback_postscript_name(alias);
                crate::project_faces::postscript_name(face, &fallback)
            }
        }
    }
}

/// Glyphs handed out so far for one font.
struct FaceUsage {
    source: FaceSource,
    /// (Original glyph id, character) -> CID.
    cid_by_glyph_char: HashMap<(u16, char), u16>,
    /// `orig_gids[cid]` is the original glyph id; index 0 is `.notdef`.
    orig_gids: Vec<u16>,
    /// `chars[cid]` is the character the CID stands for.
    chars: Vec<char>,
    /// Set as soon as any text is encoded with this face, even text the face
    /// has no glyph for: the content stream names the face in `Tf` either way,
    /// so it must be defined in `/Font`.
    referenced: bool,
    /// Characters the face has no glyph for (drawn as `.notdef`).
    uncovered: BTreeSet<char>,
}

impl FaceUsage {
    fn new(source: FaceSource) -> Self {
        Self {
            source,
            cid_by_glyph_char: HashMap::new(),
            orig_gids: vec![0],
            chars: vec!['\0'],
            referenced: false,
            uncovered: BTreeSet::new(),
        }
    }

    /// The CID of `ch`, whose glyph `face` (this font's, read once per text)
    /// has or lacks.
    fn cid_for(&mut self, face: Option<&Face<'_>>, ch: char) -> u16 {
        let gid = face
            .and_then(|face| self.drawn_glyph(face, ch))
            .unwrap_or(0);
        if gid == 0 {
            if !ch.is_control() {
                self.uncovered.insert(ch);
            }
            return 0;
        }
        if let Some(&cid) = self.cid_by_glyph_char.get(&(gid, ch)) {
            return cid;
        }
        // Past 65535 distinct pairs a CID no longer fits; show `.notdef`.
        let Ok(cid) = u16::try_from(self.orig_gids.len()) else {
            self.uncovered.insert(ch);
            return 0;
        };
        self.cid_by_glyph_char.insert((gid, ch), cid);
        self.orig_gids.push(gid);
        self.chars.push(ch);
        cid
    }

    /// The glyph `face` draws `ch` with: none for a character it lacks or
    /// maps past its glyph count, nor, in a project face, for a glyph past
    /// the bounds the preview outlines within (#4410), so the PDF and its
    /// preview leave out the same glyphs.
    fn drawn_glyph(&self, face: &Face<'_>, ch: char) -> Option<u16> {
        let gid = face.glyph_index(ch)?;
        if gid.0 >= face.number_of_glyphs() {
            return None;
        }
        if self.is_project() && !pcb_geom::glyph_within_bounds(face, gid) {
            return None;
        }
        Some(gid.0)
    }

    fn is_project(&self) -> bool {
        matches!(self.source, FaceSource::Project { .. })
    }

    /// The PDF objects the font takes: a project face's `/CIDToGIDMap`
    /// stream besides the [`REFS_PER_FONT`] every font has.
    fn ref_count(&self) -> i32 {
        REFS_PER_FONT + i32::from(self.is_project())
    }

    fn is_used(&self) -> bool {
        self.referenced
    }

    /// Six capitals derived from the kept glyph set and the font slot, so two
    /// documents with different subsets carry different names (PDF 32000-1
    /// 9.6.4). FNV-1a over the slot and glyph ids.
    fn subset_tag(&self, slot: usize) -> String {
        let mut hash: u32 = 0x811c_9dc5;
        let mut feed = |byte: u8| {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        };
        feed(slot as u8);
        for gid in &self.orig_gids {
            for byte in gid.to_be_bytes() {
                feed(byte);
            }
        }
        (0..6)
            .map(|i| {
                let letter = (hash >> (i * 5)) % 26;
                (b'A' + letter as u8) as char
            })
            .collect()
    }
}

/// Per-document record of which glyphs each embedded font must carry: the
/// bundled faces, then the project's (#4410).
pub(crate) struct FontUsage {
    faces: [FaceUsage; PdfFont::ALL.len()],
    /// One per face `project_faces` draws, in alias order.
    project: Vec<FaceUsage>,
    project_faces: ProjectFaces,
}

impl FontUsage {
    pub(super) fn new() -> Self {
        Self::with_project(ProjectFaces::default())
    }

    /// A record for a document that may draw text in `project_faces` too.
    pub(super) fn with_project(project_faces: ProjectFaces) -> Self {
        let project = (project_faces.drawn())
            .map(|(alias, face)| {
                FaceUsage::new(FaceSource::Project {
                    alias,
                    face: face.clone(),
                })
            })
            .collect();
        Self {
            faces: PdfFont::ALL.map(|font| FaceUsage::new(FaceSource::Bundled(font))),
            project,
            project_faces,
        }
    }

    /// The project faces the document may draw text in.
    pub(super) fn project(&self) -> &ProjectFaces {
        &self.project_faces
    }

    fn slot(font: PdfFont) -> usize {
        PdfFont::ALL.iter().position(|&f| f == font).unwrap_or(0)
    }

    /// The font content streams name `alias`: a project face, else the
    /// bundled one (`F1` for an alias no face has).
    fn usage_mut(&mut self, alias: &str) -> &mut FaceUsage {
        match (self.project.iter()).position(|usage| usage.source.alias() == alias) {
            Some(index) => &mut self.project[index],
            None => &mut self.faces[Self::slot(font_for_alias(alias))],
        }
    }

    /// Characters no face covers, across all faces, sorted and
    /// de-duplicated. They were drawn as `.notdef`.
    pub(super) fn uncovered_chars(&self) -> Vec<char> {
        let all: BTreeSet<char> = (self.faces.iter())
            .chain(&self.project)
            .flat_map(|f| f.uncovered.iter().copied())
            .collect();
        all.into_iter().collect()
    }

    /// Encode `text`, drawn in the font content streams name `alias`, as a
    /// PDF hex string of 2-byte CIDs (`<00010002>`), registering every glyph
    /// for embedding. Glyphs the font lacks encode as `.notdef` (CID 0).
    pub(super) fn encode(&mut self, alias: &str, text: &str) -> String {
        let usage = self.usage_mut(alias);
        usage.referenced = true;
        let source = usage.source.clone();
        let face = source.face();
        let mut out = String::with_capacity(text.len() * 4 + 2);
        out.push('<');
        for ch in text.chars() {
            out.push_str(&format!("{:04X}", usage.cid_for(face.as_ref(), ch)));
        }
        out.push('>');
        out
    }
}

/// Font that was written to the PDF, with the ref its resources entry needs.
pub(super) struct EmbeddedFont {
    /// The name content streams give it (`F1`, `P1`).
    pub alias: &'static str,
    pub type0: Ref,
}

impl FontUsage {
    /// Refs the used faces past [`RESERVED_FACES`] take, project faces
    /// included.
    pub(super) fn extra_ref_count(&self) -> i32 {
        (self.faces[RESERVED_FACES..].iter())
            .chain(&self.project)
            .filter(|f| f.is_used())
            .map(FaceUsage::ref_count)
            .sum()
    }
}

/// [`write_fonts`] for a document whose fonts are its last objects: the
/// used faces past [`RESERVED_FACES`] follow the reserved block.
pub(super) fn write_fonts_last(
    pdf: &mut Pdf,
    usage: &FontUsage,
    base: i32,
) -> Result<Vec<EmbeddedFont>, PdfError> {
    write_fonts(
        pdf,
        usage,
        base,
        base + RESERVED_FACES as i32 * REFS_PER_FONT,
    )
}

/// Write every used font's objects. Font `i < RESERVED_FACES` of
/// [`PdfFont::ALL`] owns `base + i * REFS_PER_FONT ..`; the used faces past
/// them follow one another from `extra_base`.
pub(super) fn write_fonts(
    pdf: &mut Pdf,
    usage: &FontUsage,
    base: i32,
    extra_base: i32,
) -> Result<Vec<EmbeddedFont>, PdfError> {
    let mut written = Vec::new();
    let mut next_extra = extra_base;
    // The project faces (#4410) follow the bundled ones, slot by slot.
    let all = (usage.faces.iter()).chain(&usage.project).enumerate();
    for (slot, face_usage) in all {
        if !face_usage.is_used() {
            continue;
        }
        let first = if slot < RESERVED_FACES {
            base + slot as i32 * REFS_PER_FONT
        } else {
            next_extra += face_usage.ref_count();
            next_extra - face_usage.ref_count()
        };
        let refs = FontRefs {
            type0: Ref::new(first),
            cid: Ref::new(first + 1),
            descriptor: Ref::new(first + 2),
            file: Ref::new(first + 3),
            to_unicode: Ref::new(first + 4),
            cid_to_gid: face_usage.is_project().then(|| Ref::new(first + 5)),
        };
        write_font(pdf, slot, face_usage, &refs)?;
        written.push(EmbeddedFont {
            alias: face_usage.source.alias(),
            type0: refs.type0,
        });
    }
    Ok(written)
}

struct FontRefs {
    type0: Ref,
    cid: Ref,
    descriptor: Ref,
    file: Ref,
    to_unicode: Ref,
    /// A project face's `/CIDToGIDMap` stream; a bundled face maps CIDs to
    /// glyphs as `/Identity`.
    cid_to_gid: Option<Ref>,
}

/// `gids` with each glyph once, in the order first seen.
fn each_once(gids: &[u16]) -> Vec<u16> {
    let mut seen = HashSet::new();
    gids.iter()
        .copied()
        .filter(|gid| seen.insert(*gid))
        .collect()
}

/// The `/CIDToGIDMap` stream of a font whose CID `i` draws original glyph
/// `orig_gids[i]` and whose subset's glyph `j` is original glyph `keep[j]`:
/// two bytes per CID, the subset glyph it draws.
fn cid_to_gid_map(orig_gids: &[u16], keep: &[u16]) -> Vec<u8> {
    let mut new_gid: HashMap<u16, u16> = HashMap::new();
    for (new, &orig) in keep.iter().enumerate() {
        new_gid.entry(orig).or_insert(new as u16);
    }
    (orig_gids.iter())
        .flat_map(|orig| new_gid.get(orig).copied().unwrap_or(0).to_be_bytes())
        .collect()
}

fn write_font(
    pdf: &mut Pdf,
    slot: usize,
    usage: &FaceUsage,
    refs: &FontRefs,
) -> Result<(), PdfError> {
    let face = (usage.source.face()).ok_or_else(|| {
        let alias = usage.source.alias();
        PdfError::Font(format!("font {alias} does not parse"))
    })?;
    let face = &face;
    let font_name = usage.source.base_name(face);
    // A project face (#4410) carries each glyph once, so its subset is one
    // the whole-face check bounds (`ProjectFaces`); its CIDs, one per
    // glyph and character as in a bundled face, reach the glyphs through
    // a `/CIDToGIDMap`. A bundled face's subset has a glyph per CID.
    let mut keep = match refs.cid_to_gid {
        Some(_) => each_once(&usage.orig_gids),
        None => usage.orig_gids.clone(),
    };
    let (bytes, index) = usage.source.bytes();
    let subset = subset_truetype_at(bytes, index, &mut keep)
        .map_err(|e| PdfError::Font(format!("{font_name}: {e}")))?;

    let base_name = format!("{}+{font_name}", usage.subset_tag(slot));
    let base = Name(base_name.as_bytes());
    let info = SystemInfo {
        registry: Str(b"Adobe"),
        ordering: Str(b"Identity"),
        supplement: 0,
    };

    pdf.type0_font(refs.type0)
        .base_font(base)
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(refs.cid)
        .to_unicode(refs.to_unicode);

    let upm = f32::from(face.units_per_em()).max(1.0);
    let to_1000 = |v: f32| v * 1000.0 / upm;
    let width = |&gid: &u16| to_1000(face.glyph_hor_advance(GlyphId(gid)).map_or(0.0, f32::from));
    let mut cid = pdf.cid_font(refs.cid);
    cid.subtype(CidFontType::Type2)
        .base_font(base)
        .system_info(info)
        .font_descriptor(refs.descriptor);
    match refs.cid_to_gid {
        // One width per CID, from the glyph the CID draws.
        Some(map) => {
            cid.cid_to_gid_map_stream(map);
            cid.widths()
                .consecutive(0, usage.orig_gids.iter().map(width));
        }
        None => {
            cid.cid_to_gid_map_predefined(Name(b"Identity"));
            cid.widths().consecutive(0, keep.iter().map(width));
        }
    }
    cid.finish();
    if let Some(map) = refs.cid_to_gid {
        pdf.stream(map, &cid_to_gid_map(&usage.orig_gids, &keep));
    }

    let bbox = face.global_bounding_box();
    let mut flags = FontFlags::NON_SYMBOLIC;
    if face.is_monospaced() {
        flags |= FontFlags::FIXED_PITCH;
    }
    let mut descriptor = pdf.font_descriptor(refs.descriptor);
    descriptor
        .name(base)
        .flags(flags)
        .bbox(Rect::new(
            to_1000(f32::from(bbox.x_min)),
            to_1000(f32::from(bbox.y_min)),
            to_1000(f32::from(bbox.x_max)),
            to_1000(f32::from(bbox.y_max)),
        ))
        .italic_angle(face.italic_angle())
        .ascent(to_1000(f32::from(face.ascender())))
        .descent(to_1000(f32::from(face.descender())))
        .cap_height(to_1000(f32::from(
            face.capital_height().unwrap_or(face.ascender()),
        )))
        .stem_v(if face.is_bold() { 120.0 } else { 80.0 })
        .font_file2(refs.file);
    descriptor.finish();

    let mut file = pdf.stream(refs.file, &subset);
    file.pair(Name(b"Length1"), subset.len() as i32);
    file.finish();

    let mut cmap = UnicodeCmap::new(Name(b"Adobe-Identity-UCS"), info);
    for (cid, &ch) in usage.chars.iter().enumerate().skip(1) {
        cmap.pair(cid as u16, ch);
    }
    pdf.cmap(refs.to_unicode, &cmap.finish());
    Ok(())
}
