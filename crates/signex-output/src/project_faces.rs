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
//! it are drawn; a family none of whose faces can be is drawn in the bundled
//! default and said once per export ([`ProjectFaces::undrawn`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use pcb_geom::{FaceBytes, FaceLookup, FaceWanted, ListedFile, ProjectFace};
use signex_types::font::FaceStyle;
use signex_types::project::FontEmbedding;
use signex_types::schematic::{FontUses, SchematicSheet};
use ttf_parser::Face;

/// Most project faces one export draws in.
pub const MAX_EXPORT_FACES: usize = 16;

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
    /// Its faces do not allow embedding (`OS/2.fsType`).
    NotEmbeddable,
    /// The export already draws [`MAX_EXPORT_FACES`] other faces.
    TooManyFaces,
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
    pub fn new(files: Vec<(Vec<ProjectFace>, Vec<String>)>) -> Self {
        let mut usable: Vec<&FaceBytes> = (files.iter())
            .flat_map(|(faces, _)| faces.iter().map(|face| &face.face))
            .filter(|face| why_undrawn(face).is_none())
            .collect();
        usable.sort_by(|a, b| a.id().cmp(b.id()));
        usable.dedup_by(|a, b| a.id() == b.id());
        let drawn: Vec<FaceBytes> = (usable.into_iter())
            .take(MAX_EXPORT_FACES)
            .cloned()
            .collect();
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
                    .map(|face| why_undrawn(&face.face).unwrap_or(UndrawnFont::TooManyFaces))
                    .next();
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

/// Why `face` cannot be embedded, if it cannot.
fn why_undrawn(face: &FaceBytes) -> Option<UndrawnFont> {
    if !face.is_truetype() {
        return Some(UndrawnFont::NotTrueType);
    }
    let Some(parsed) = parse(face) else {
        return Some(UndrawnFont::NotTrueType);
    };
    (crate::font_file::face_embedding(&parsed) == FontEmbedding::Restricted)
        .then_some(UndrawnFont::NotEmbeddable)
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

#[cfg(test)]
#[path = "project_faces_tests.rs"]
mod tests;
