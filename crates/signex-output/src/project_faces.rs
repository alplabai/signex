//! The project font faces a schematic export draws text in (#4410): the
//! faces of the files the project's fonts tab accepted, from the bytes the
//! caller already holds, so nothing here reads a file. A text whose family
//! one of them registers takes the face a board string would take
//! (`pcb_geom::project_face_lookup`); any other text takes a bundled face,
//! as before. The fonts tab refuses a file for a bundled or installed
//! family, so a project file never replaces one.
//!
//! A face is drawn under its own alias (`P1`, `P2`, ...) next to the
//! bundled `F1`-`F6`. Only TrueType faces whose embedding permission allows
//! a subset of their outlines, and whose subset builds, are drawn (checked
//! off the UI thread when the font read lands, [`check_export_face`]); a family
//! none of whose faces can be is drawn in the bundled default and said once
//! per export ([`ProjectFaces::undrawn`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use pcb_geom::{FaceBytes, FaceLookup, FaceWanted, ListedFile, ProjectFace};
use signex_types::font::FaceStyle;
use signex_types::pcb_text_face::FaceRef;
use signex_types::project::FontEmbedding;
use signex_types::schematic::{FontUses, SchematicSheet};
use ttf_parser::Face;

/// Most project faces one export draws in.
pub const MAX_EXPORT_FACES: usize = 16;

/// Most bytes of project font data one export embeds, each drawn face
/// counted as the subset of all its glyphs: what one project may load
/// (`MAX_PROJECT_FONT_TOTAL_BYTES`). The faces of a collection share the
/// file's bytes, so without it each could embed the whole file.
pub const MAX_EXPORT_FONT_BYTES: usize = 64 * 1024 * 1024;

/// The alias of drawn face `i`, as content streams and `/Font` name it.
const ALIASES: [&str; MAX_EXPORT_FACES] = [
    "P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8", "P9", "P10", "P11", "P12", "P13", "P14", "P15",
    "P16",
];

/// Why a family the project gives a file for is not drawn from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndrawnFont {
    /// Its faces have no TrueType outlines, the only ones embedded.
    NotTrueType,
    /// Its faces do not read as fonts.
    Unreadable,
    /// Its faces' tables do not hold together (a glyph or a metric past
    /// its table, tables larger than the file): no subset of them builds.
    Damaged,
    /// Its faces do not allow embedding (`OS/2.fsType`).
    NotEmbeddable,
    /// Its faces may be embedded only whole (`OS/2.fsType` bit 8); an
    /// export embeds the glyphs it uses.
    NoSubsetting,
    /// Its faces may embed only bitmaps (`OS/2.fsType` bit 9); an export
    /// embeds outlines.
    BitmapOnly,
    /// The export already draws [`MAX_EXPORT_FACES`] other faces.
    TooManyFaces,
    /// The faces the export already draws hold [`MAX_EXPORT_FONT_BYTES`].
    TooMuchFontData,
}

/// The project faces of one export. Empty (the default) draws every text in
/// a bundled face. Cheap to clone: the faces are shared.
#[derive(Debug, Clone, Default)]
pub struct ProjectFaces(Option<Arc<Held>>);

#[derive(Debug)]
struct Held {
    /// Per accepted file, the faces drawn from it and the families (trimmed,
    /// lower case) the project accepted it for.
    files: Vec<(Vec<ProjectFace>, Vec<String>)>,
    /// The drawn faces, by file and index: `ALIASES[i]` names `drawn[i]`.
    drawn: Vec<FaceBytes>,
    /// Per accepted family no face of which is drawn, why.
    undrawn: BTreeMap<String, UndrawnFont>,
}

impl ProjectFaces {
    /// The faces of `files`: per file the project accepted, its faces
    /// (`pcb_geom::project_faces`) and the families it was accepted for.
    /// A face is drawn only as its [`check_export_face`] result in `checks`
    /// says, so nothing is parsed or subset here; a face with no result yet
    /// (its font read has not landed) is neither drawn nor said. Faces of
    /// the families `used` names (lower case: those the exported texts are
    /// in) come first for the [`MAX_EXPORT_FACES`] and
    /// [`MAX_EXPORT_FONT_BYTES`] limits, so an unused face never pushes out
    /// a used one.
    pub fn new(
        files: Vec<(Vec<ProjectFace>, Vec<String>)>,
        checks: &FaceChecks,
        used: impl Fn(&str) -> bool,
    ) -> Self {
        Self::within(files, checks, used, MAX_EXPORT_FONT_BYTES)
    }

    /// [`Self::new`], embedding at most `max_bytes` of project font data.
    fn within(
        files: Vec<(Vec<ProjectFace>, Vec<String>)>,
        checks: &FaceChecks,
        used: impl Fn(&str) -> bool,
        max_bytes: usize,
    ) -> Self {
        let mut wanted: BTreeSet<&FaceRef> = BTreeSet::new();
        for (faces, listed) in &files {
            let used_here = |face: &&ProjectFace| {
                (face.families.iter())
                    .any(|family| listed.contains(family) && used(family.as_str()))
            };
            wanted.extend(faces.iter().filter(used_here).map(|face| face.face.id()));
        }
        let mut all: Vec<&FaceBytes> = (files.iter())
            .flat_map(|(faces, _)| faces.iter().map(|face| &face.face))
            .collect();
        // Used faces first, then by file and index.
        all.sort_by(|a, b| {
            let unused = |face: &FaceBytes| !wanted.contains(face.id());
            (unused(a), a.id()).cmp(&(unused(b), b.id()))
        });
        all.dedup_by(|a, b| a.id() == b.id());
        let (drawn, refused) = pick_drawn(&all, checks, max_bytes);
        let is_drawn = |face: &FaceBytes| drawn.iter().any(|d| d.id() == face.id());
        let kept: Vec<(Vec<ProjectFace>, Vec<String>)> = (files.iter())
            .map(|(faces, listed)| {
                let faces = faces.iter().filter(|face| is_drawn(&face.face));
                (faces.cloned().collect(), listed.clone())
            })
            .collect();
        // A family drawn from one file is drawn, whatever another file says.
        let drawn_family = |family: &String| {
            (kept.iter()).any(|(faces, listed)| {
                listed.contains(family) && faces.iter().any(|face| face.families.contains(family))
            })
        };
        let mut undrawn = BTreeMap::new();
        for (faces, listed) in &files {
            for family in listed {
                if undrawn.contains_key(family) || drawn_family(family) {
                    continue;
                }
                let why = (faces.iter())
                    .filter(|face| face.families.contains(family))
                    .find_map(|face| refused.get(face.face.id()).copied());
                if let Some(why) = why {
                    undrawn.insert(family.clone(), why);
                }
            }
        }
        if drawn.is_empty() && undrawn.is_empty() {
            return Self::default();
        }
        Self(Some(Arc::new(Held {
            files: kept,
            drawn,
            undrawn,
        })))
    }

    /// Whether no text is drawn in a project face.
    pub fn is_empty(&self) -> bool {
        self.0.as_ref().is_none_or(|held| held.drawn.is_empty())
    }

    /// The alias of the face a text in `family`, `style` is drawn in, if
    /// the project gives one.
    pub(crate) fn alias_of(&self, family: &str, style: FaceStyle) -> Option<&'static str> {
        let held = self.0.as_ref()?;
        let wanted = FaceWanted {
            family: pcb_geom::listed_family(family),
            bold: style.bold,
            italic: style.italic,
        };
        let files = (held.files.iter()).map(|(faces, listed)| ListedFile { faces, listed });
        let FaceLookup::Ready(face) = pcb_geom::project_face_lookup(files, &wanted) else {
            return None;
        };
        let slot = held.drawn.iter().position(|d| d.id() == face.id())?;
        ALIASES.get(slot).copied()
    }

    /// Whether `alias` names a project face rather than a bundled one.
    pub(crate) fn is_project_alias(alias: &str) -> bool {
        Self::project_alias(alias).is_some()
    }

    /// `alias` as the project alias it is, if it is one.
    pub(crate) fn project_alias(alias: &str) -> Option<&'static str> {
        ALIASES.into_iter().find(|own| *own == alias)
    }

    /// The face drawn under `alias`.
    pub(crate) fn face(&self, alias: &str) -> Option<&FaceBytes> {
        let slot = ALIASES.iter().position(|a| *a == alias)?;
        self.0.as_ref()?.drawn.get(slot)
    }

    /// The faces drawn, each with its alias, in alias order.
    pub(crate) fn drawn(&self) -> impl Iterator<Item = (&'static str, &FaceBytes)> {
        let drawn = self.0.as_ref().map_or(&[][..], |held| &held.drawn[..]);
        ALIASES.into_iter().zip(drawn)
    }

    /// The face under `alias`, read for its glyphs and metrics.
    pub(crate) fn parsed(&self, alias: &str) -> Option<Face<'_>> {
        parse(self.face(alias)?)
    }

    /// Cap height per em of the face under `alias`, as the canvas sizes a
    /// text by it ([`signex_types::font::mm_per_em`]).
    pub(crate) fn mm_per_em(&self, alias: &str) -> Option<f32> {
        let face = self.parsed(alias)?;
        let upm = f32::from(face.units_per_em());
        let cap = f32::from(face.capital_height().unwrap_or(face.ascender()));
        let ratio = cap / upm;
        (ratio.is_finite() && ratio > 0.0).then(|| ratio.max(signex_types::font::MIN_MM_PER_EM))
    }

    /// Why texts in `family` are not drawn from the project's file, if they
    /// are not though the project gives one.
    pub fn undrawn(&self, family: &str) -> Option<UndrawnFont> {
        let held = self.0.as_ref()?;
        held.undrawn.get(&pcb_geom::listed_family(family)).copied()
    }

    /// The families some text of `sheets` is in that [`Self::undrawn`]
    /// names, each once, sorted: what one export says.
    pub fn undrawn_in<'a>(
        &self,
        sheets: impl IntoIterator<Item = &'a SchematicSheet>,
    ) -> Vec<(String, UndrawnFont)> {
        if self.0.as_ref().is_none_or(|held| held.undrawn.is_empty()) {
            return Vec::new();
        }
        let mut uses = FontUses::default();
        for sheet in sheets {
            uses.add_sheet(sheet);
        }
        (uses.families())
            .filter_map(|family| Some((family.to_string(), self.undrawn(family)?)))
            .collect()
    }
}

/// The face's own bytes, read.
pub(crate) fn parse(face: &FaceBytes) -> Option<Face<'_>> {
    Face::parse(face.bytes(), face.id().index).ok()
}

/// What an export may embed of one project face: the bytes the subset of
/// all its glyphs takes, at least what an export embeds of it, or why it
/// is not drawn.
pub type FaceCheck = Result<usize, UndrawnFont>;

/// [`FaceCheck`] per face, by its file (named by the hash of its content)
/// and index: the content never changes under a name, so a result never
/// goes stale.
pub type FaceChecks = BTreeMap<FaceRef, FaceCheck>;

/// Check `face` for export: its permission, then a subset of all its
/// glyphs, so a damaged face falls back to the bundled default rather than
/// fail an export. It parses and copies the face, so the caller runs it
/// off the UI thread, once per face, when the font read lands.
pub fn check_export_face(face: &FaceBytes) -> FaceCheck {
    match why_refused(face) {
        Some(why) => Err(why),
        None => whole_subset_bytes(face),
    }
}

/// The faces drawn, in the order of `faces`, and why each other one is not.
/// A face is drawn while its check passed, fewer than [`MAX_EXPORT_FACES`]
/// are and the subsets of all their glyphs stay within `max_bytes`. A face
/// with no check is skipped: neither drawn nor said.
fn pick_drawn(
    faces: &[&FaceBytes],
    checks: &FaceChecks,
    max_bytes: usize,
) -> (Vec<FaceBytes>, BTreeMap<FaceRef, UndrawnFont>) {
    let mut drawn: Vec<FaceBytes> = Vec::new();
    let mut refused = BTreeMap::new();
    let mut spent = 0usize;
    for &face in faces {
        let Some(check) = checks.get(face.id()) else {
            continue;
        };
        let why = match *check {
            Err(why) => why,
            Ok(_) if drawn.len() == MAX_EXPORT_FACES => UndrawnFont::TooManyFaces,
            Ok(bytes) => match spent.checked_add(bytes).filter(|total| *total <= max_bytes) {
                Some(total) => {
                    spent = total;
                    drawn.push(face.clone());
                    continue;
                }
                None => UndrawnFont::TooMuchFontData,
            },
        };
        refused.insert(face.id().clone(), why);
    }
    (drawn, refused)
}

/// Why `face` may not be embedded, if its permission or its outlines say
/// so: only TrueType outlines a face allows embedding as a subset are. The
/// reader takes `OS/2.fsType` bits 8 and 9 from version 2 of the table on.
fn why_refused(face: &FaceBytes) -> Option<UndrawnFont> {
    if !face.is_truetype() {
        return Some(UndrawnFont::NotTrueType);
    }
    let Some(parsed) = parse(face) else {
        return Some(UndrawnFont::Unreadable);
    };
    if crate::font_file::face_embedding(&parsed) == FontEmbedding::Restricted {
        return Some(UndrawnFont::NotEmbeddable);
    }
    let os2 = parsed.tables().os2.as_ref();
    if os2.is_some_and(|os2| !os2.is_subsetting_allowed()) {
        return Some(UndrawnFont::NoSubsetting);
    }
    if os2.is_some_and(|os2| !os2.is_outline_embedding_allowed()) {
        return Some(UndrawnFont::BitmapOnly);
    }
    None
}

/// The size of the subset of every glyph of `face`, at least what an
/// export embeds of it, or [`UndrawnFont::Damaged`] when it does not build.
/// The face reader reads the glyph and metric tables only when asked, so a
/// face that parses may still not subset. Once this one builds, a subset of
/// fewer glyphs, each kept once, builds too (`pdf::embed`).
fn whole_subset_bytes(face: &FaceBytes) -> Result<usize, UndrawnFont> {
    let count = parse(face).map_or(0, |parsed| parsed.number_of_glyphs());
    let mut keep: Vec<u16> = (0..count.max(1)).collect();
    crate::pdf::subset::subset_truetype_at(face.bytes(), face.id().index, &mut keep)
        .map(|subset| subset.len())
        .map_err(|_| UndrawnFont::Damaged)
}

/// The longest PostScript name record read, bytes, and the records of that
/// kind read per face, as `pcb_geom` bounds a face's family names: a
/// project file is untrusted.
const MAX_NAME_RECORD_BYTES: usize = 256;
const MAX_NAME_RECORDS: usize = 16;

/// The PostScript name a PDF names the face by: the first of its own that
/// reads, cut to the letters a name keeps, else `fallback`.
pub(crate) fn postscript_name(face: &Face<'_>, fallback: &str) -> String {
    let own = (face.names().into_iter())
        .filter(|name| name.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
        .take(MAX_NAME_RECORDS)
        .filter(|name| name.name.len() <= MAX_NAME_RECORD_BYTES)
        .filter_map(|name| name.to_string())
        .map(|own| -> String {
            (own.chars())
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                .take(48)
                .collect()
        })
        .find(|name| !name.is_empty());
    own.unwrap_or_else(|| fallback.to_string())
}

/// The name a PDF names the project face under `alias` by when the face
/// gives none [`postscript_name`] keeps.
pub(crate) fn fallback_postscript_name(alias: &str) -> String {
    format!("Project-{alias}")
}

#[cfg(test)]
#[path = "project_faces_tests.rs"]
mod tests;
