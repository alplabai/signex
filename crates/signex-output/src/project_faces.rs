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
//! per export ([`ProjectFaces::undrawn`]). An export draws a face's default
//! instance only, so a cut the canvas draws at another weight of a variable
//! face prints in the bundled cut, said ([`UndrawnFont::VariableWeight`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use pcb_geom::{FaceBytes, FaceLookup, FaceWanted, ListedFile, ProjectFace};
use signex_i18n_ids::{Translatable, ids};
use signex_types::font::{FaceStyle, requested_family};
use signex_types::pcb_text_face::FaceRef;
use signex_types::project::FontEmbedding;
use signex_types::schematic::{FontUses, SchematicSheet, drawn_text_asks};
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

/// Why a family the project gives a file for is not drawn from it, or, for
/// [`Self::NoBoldFace`], drawn from it but not bold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UndrawnFont {
    /// The face is variable and the canvas draws its texts of this cut at
    /// `weight`, not at the `default` weight of the face's default instance,
    /// the only one an export draws: those texts print in the bundled cut.
    VariableWeight { weight: u16, default: u16 },
    /// Bold texts are drawn from the file in its face nearest bold, of
    /// `weight`, which is not bold (under
    /// [`signex_types::font::BOLD_ENOUGH_WEIGHT`]): the project's files hold
    /// no bold face. The canvas draws them so too.
    NoBoldFace { weight: u16 },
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

impl UndrawnFont {
    /// The warning an export gives for the texts of `family` (as the
    /// project spells it) printed so. The app's exports and `signex-batch`
    /// say it alike (#4480).
    pub fn warning(self, family: &str) -> Translatable {
        let line = match self {
            Self::VariableWeight { weight, default } => {
                Translatable::new(ids::PROJECT_FONTS_EXPORT_VARIABLE_WEIGHT)
                    .arg("weight", u32::from(weight))
                    .arg("default", u32::from(default))
            }
            Self::NoBoldFace { weight } => Translatable::new(ids::PROJECT_FONTS_EXPORT_NO_BOLD)
                .arg("weight", u32::from(weight)),
            Self::NotTrueType => Translatable::new(ids::PROJECT_FONTS_EXPORT_NOT_TRUETYPE),
            Self::Unreadable => Translatable::new(ids::PROJECT_FONTS_EXPORT_UNREADABLE),
            Self::Damaged => Translatable::new(ids::PROJECT_FONTS_EXPORT_DAMAGED),
            Self::NotEmbeddable => Translatable::new(ids::PROJECT_FONTS_EXPORT_NOT_EMBEDDABLE),
            Self::NoSubsetting => Translatable::new(ids::PROJECT_FONTS_EXPORT_NO_SUBSETTING),
            Self::BitmapOnly => Translatable::new(ids::PROJECT_FONTS_EXPORT_BITMAP_ONLY),
            Self::TooManyFaces => {
                Translatable::new(ids::PROJECT_FONTS_EXPORT_TOO_MANY).arg("max", MAX_EXPORT_FACES)
            }
            Self::TooMuchFontData => Translatable::new(ids::PROJECT_FONTS_EXPORT_TOO_LARGE)
                .arg("megabytes", MAX_EXPORT_FONT_BYTES / (1024 * 1024)),
        };
        line.arg("family", family.to_string())
    }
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
    /// Per accepted file, every face, drawn or not, and the families it
    /// was accepted for: the faces the canvas draws the family from.
    every: Vec<(Vec<ProjectFace>, Vec<String>)>,
    /// The weights each face of `every` draws, read on first use.
    weights: OnceLock<BTreeMap<FaceRef, FaceWeights>>,
}

/// The weights one face draws.
#[derive(Debug, Clone, Copy)]
struct FaceWeights {
    /// On the canvas: its `wght` axis for a variable face, else its one
    /// weight twice.
    span: (u16, u16),
    /// In an export: the weight of its default instance.
    default: u16,
}

impl Held {
    fn weights(&self) -> &BTreeMap<FaceRef, FaceWeights> {
        self.weights.get_or_init(|| {
            (self.every.iter())
                .flat_map(|(faces, _)| faces)
                .filter_map(|face| Some((face.face.id().clone(), face_weights(&face.face)?)))
                .collect()
        })
    }

    /// The faces of `family` (trimmed, lower case) the project accepted,
    /// those of the slant `italic` asks when it has any, as the canvas's
    /// shaper pools them (`signex_gfx::pipeline::held_weight`).
    fn pool(&self, family: &str, italic: bool) -> Vec<&FaceBytes> {
        let mut faces: Vec<&FaceBytes> = (self.every.iter())
            .filter(|(_, listed)| listed.iter().any(|own| own == family))
            .flat_map(|(faces, _)| faces)
            .filter(|face| face.families.iter().any(|own| own == family))
            .map(|face| &face.face)
            .collect();
        faces.sort_by(|a, b| a.id().cmp(b.id()));
        faces.dedup_by(|a, b| a.id() == b.id());
        let slanted: Vec<&FaceBytes> = (faces.iter().copied())
            .filter(|face| face.is_italic() == italic)
            .collect();
        if slanted.is_empty() { faces } else { slanted }
    }

    /// The alias `face` is drawn under, if it is drawn.
    fn alias(&self, face: &FaceBytes) -> Option<&'static str> {
        let slot = self.drawn.iter().position(|d| d.id() == face.id())?;
        ALIASES.get(slot).copied()
    }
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
            every: files,
            weights: OnceLock::new(),
        })))
    }

    /// Whether no text is drawn in a project face.
    pub fn is_empty(&self) -> bool {
        self.0.as_ref().is_none_or(|held| held.drawn.is_empty())
    }

    /// The alias of the face a text in `family`, `style` is drawn in, if
    /// the project gives one.
    pub(crate) fn alias_of(&self, family: &str, style: FaceStyle) -> Option<&'static str> {
        let drawn = self.drawn_as(family, style)?.ok()?;
        Some(drawn.0)
    }

    /// How a text in `family`, `style` is drawn: from the project face under
    /// the alias, with what is said of it, or in a bundled face though the
    /// project draws `family` from a file, with why. None when no face of
    /// `family` is drawn from the project's files.
    ///
    /// The canvas draws the weight nearest the asked one that the family's
    /// faces hold, a variable face holding its whole `wght` axis
    /// ([`signex_types::font::nearest_held_weight`], #4403). An export draws
    /// a face's default instance only, so it draws a drawn face whose
    /// default is that weight; when only a variable face holds it, the text
    /// prints in the bundled cut instead, said, rather than in another
    /// weight than on screen.
    fn drawn_as(&self, family: &str, style: FaceStyle) -> Option<DrawnAs> {
        use signex_types::font::{BOLD_ENOUGH_WEIGHT, BOLD_WEIGHT, REGULAR_WEIGHT};
        let held = self.0.as_ref()?;
        let key = pcb_geom::listed_family(family);
        let wanted = FaceWanted {
            family: key.clone(),
            bold: style.bold,
            italic: style.italic,
        };
        let files = (held.files.iter()).map(|(faces, listed)| ListedFile { faces, listed });
        let FaceLookup::Ready(picked) = pcb_geom::project_face_lookup(files, &wanted) else {
            return None;
        };
        let weights = held.weights();
        let default_of = |face: &FaceBytes| weights.get(face.id()).map(|w| w.default);
        let pool = held.pool(&key, style.italic);
        let asked = if style.bold {
            BOLD_WEIGHT
        } else {
            REGULAR_WEIGHT
        };
        let spans = (pool.iter()).filter_map(|face| weights.get(face.id()).map(|w| w.span));
        let face = match signex_types::font::nearest_held_weight(spans, asked) {
            Some(weight) if default_of(picked) != Some(weight) => {
                let drawn_at = (pool.iter().copied())
                    .find(|&face| held.alias(face).is_some() && default_of(face) == Some(weight));
                let variable = (pool.iter())
                    .filter_map(|face| weights.get(face.id()))
                    .find(|w| w.span.0 < w.span.1 && (w.span.0..=w.span.1).contains(&weight));
                match (drawn_at, variable) {
                    (Some(face), _) => face,
                    (None, Some(variable)) => {
                        let default = variable.default;
                        return Some(Err(UndrawnFont::VariableWeight { weight, default }));
                    }
                    // A static face of that weight that is not drawn: the
                    // face the lookup picks, as before.
                    (None, None) => picked,
                }
            }
            _ => picked,
        };
        let alias = held.alias(face)?;
        let unbold = (default_of(face))
            .filter(|&weight| style.bold && weight < BOLD_ENOUGH_WEIGHT)
            .map(|weight| UndrawnFont::NoBoldFace { weight });
        Some(Ok((alias, unbold)))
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

    /// Cap height per em of the face under `alias`, by the rule the canvas
    /// sizes a text by: its stated cap height, else the top of its `H`
    /// ([`signex_types::font::cap_height_per_em`]), else
    /// [`signex_types::font::FALLBACK_MM_PER_EM`] as the canvas falls back
    /// to. None only when `alias` names no project face.
    pub(crate) fn mm_per_em(&self, alias: &str) -> Option<f32> {
        let face = self.parsed(alias)?;
        let ratio = signex_types::font::cap_height_per_em(
            face.units_per_em(),
            face.capital_height(),
            || {
                let h = face.glyph_index('H')?;
                face.glyph_bounding_box(h).map(|b| b.y_max)
            },
        );
        let usable = ratio.and_then(signex_types::font::usable_mm_per_em);
        Some(usable.unwrap_or(signex_types::font::FALLBACK_MM_PER_EM))
    }

    /// Why texts in `family` are not drawn from the project's file, if they
    /// are not though the project gives one.
    pub fn undrawn(&self, family: &str) -> Option<UndrawnFont> {
        let held = self.0.as_ref()?;
        held.undrawn.get(&pcb_geom::listed_family(family)).copied()
    }

    /// What one export says of the texts of `sheets` (families trimmed,
    /// lower case): each family some text is in that [`Self::undrawn`]
    /// names, and each family a text of which prints otherwise than its
    /// cut asks ([`UndrawnFont::VariableWeight`],
    /// [`UndrawnFont::NoBoldFace`]). Each pair once, sorted.
    pub fn undrawn_in<'a>(
        &self,
        sheets: impl IntoIterator<Item = &'a SchematicSheet>,
    ) -> Vec<(String, UndrawnFont)> {
        let Some(held) = self.0.as_ref() else {
            return Vec::new();
        };
        let sheets: Vec<&SchematicSheet> = sheets.into_iter().collect();
        let mut said = BTreeSet::new();
        if !held.undrawn.is_empty() {
            let mut uses = FontUses::default();
            for sheet in &sheets {
                uses.add_sheet(sheet);
            }
            let undrawn = (uses.families())
                .filter_map(|family| Some((family.to_string(), self.undrawn(family)?)));
            said.extend(undrawn);
        }
        if !held.drawn.is_empty() {
            // Only the texts the export prints (`drawn_text_asks`).
            for ask in sheets.iter().flat_map(|sheet| drawn_text_asks(sheet)) {
                let Some(family) = requested_family(ask.own.as_deref(), ask.document.as_deref())
                else {
                    continue;
                };
                let style = FaceStyle {
                    bold: ask.bold,
                    italic: ask.italic,
                };
                let why = match self.drawn_as(family, style) {
                    Some(Err(why) | Ok((_, Some(why)))) => why,
                    _ => continue,
                };
                said.insert((pcb_geom::listed_family(family), why));
            }
        }
        said.into_iter().collect()
    }
}

/// [`ProjectFaces::drawn_as`]: the alias and what is said of the text, or
/// why it takes a bundled face.
type DrawnAs = Result<(&'static str, Option<UndrawnFont>), UndrawnFont>;

/// The weights `face` draws: a static face its one weight; a variable face
/// its `wght` axis on the canvas, as the shaper reads it
/// (`signex_gfx::pipeline::held_weight`), and its default instance in an
/// export. None when it does not read.
fn face_weights(face: &FaceBytes) -> Option<FaceWeights> {
    use signex_types::font::{axis_weight, wght_axis_span};
    let parsed = parse(face)?;
    let own = parsed.weight().to_number();
    let wght = ttf_parser::Tag::from_bytes(b"wght");
    let axis = (parsed.variation_axes().into_iter()).find(|axis| axis.tag == wght);
    let spanned = axis.and_then(|axis| {
        let span = wght_axis_span(axis.min_value, axis.max_value)?;
        Some((span, axis_weight(axis.def_value).clamp(span.0, span.1)))
    });
    let (span, default) = spanned.unwrap_or(((own, own), own));
    Some(FaceWeights { span, default })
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
