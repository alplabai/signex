//! Loading a font collection (`.ttc`) face by face (#3453). The font system
//! takes whole files, and a whole collection would register every family in
//! it, listed or not. So each face the project lists is cut out as a
//! standalone single-face font, and only those reach the font system.
//! Rules: `docs/PROJECT_TAB.md`, "Fonts".

use signex_i18n::{Translatable, ids};

use crate::fonts::project_fonts::LoadedContent;

/// The family names the font database registers, per face of `bytes`: the
/// same `fontdb` parse the font system uses, every name record of every
/// platform and language, not one name per face. No face at all means the
/// bytes are not a font. Each face comes with its index in the file.
pub(super) fn registered_families(bytes: &[u8]) -> Vec<(usize, Vec<String>)> {
    let mut db = fontdb::Database::new();
    db.load_font_data(bytes.to_vec());
    db.faces()
        .map(|face| {
            let names = face.families.iter().map(|(name, _)| name.clone());
            (face.index as usize, names.collect())
        })
        .collect()
}

/// Whether `path` is a collection already in the font system that lacks a
/// face for a family the project lists: another project loaded it for other
/// families, so it is read again and the missing faces are loaded (#3453).
pub(super) fn lacks_listed_face(path: &str, listed: &[&str], content: &LoadedContent) -> bool {
    is_collection_path(path)
        && listed.iter().any(|family| {
            !content
                .families
                .iter()
                .any(|name| is_listed(&[*family], name))
        })
}

pub(super) fn is_listed(listed: &[&str], family: &str) -> bool {
    listed
        .iter()
        .any(|name| name.trim().eq_ignore_ascii_case(family.trim()))
}

/// Whether one face's names include a family the project lists.
pub(super) fn names_listed(face: &[String], listed: &[&str]) -> bool {
    face.iter().any(|name| is_listed(listed, name))
}

/// The names registered for a file: those of its faces that name a family
/// the project lists for it, each once, sorted. A collection's other faces
/// are skipped, so no family resolves from a file it was not listed under.
pub(super) fn listed_face_names(faces: Vec<Vec<String>>, listed: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = (faces.into_iter())
        .filter(|face| names_listed(face, listed))
        .flatten()
        .collect();
    names.sort();
    names.dedup();
    names
}

/// One face to hand to the font system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FaceFile {
    pub bytes: Vec<u8>,
    /// Every family name the font database registers for the face.
    pub families: Vec<String>,
}

/// Whether `bytes` is a collection: it starts with the `ttcf` tag.
pub(super) fn is_collection(bytes: &[u8]) -> bool {
    bytes.starts_with(b"ttcf")
}

/// Whether a stored path names a collection by its extension.
pub(super) fn is_collection_path(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("ttc") || ext.eq_ignore_ascii_case("otc"))
}

fn be16(bytes: &[u8], at: usize) -> Option<usize> {
    let word = bytes.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_be_bytes([word[0], word[1]])))
}

fn be32(bytes: &[u8], at: usize) -> Option<usize> {
    let word = bytes.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_be_bytes([word[0], word[1], word[2], word[3]])).ok()
}

/// Face `index` of the collection as a standalone font: its table directory
/// with the tables copied behind it, each padded to four bytes. The
/// checksums are copied as they are; the font database reads none of them.
/// `None` when the collection has no such face or a table lies outside the
/// file, or the tables add up to more than the file holds (shared tables
/// cannot make a small file expand into a large one).
pub(super) fn single_face(bytes: &[u8], index: usize) -> Option<Vec<u8>> {
    if !is_collection(bytes) || index >= be32(bytes, 8)? {
        return None;
    }
    let face = be32(bytes, 12usize.checked_add(index.checked_mul(4)?)?)?;
    let tables = be16(bytes, face.checked_add(4)?)?;
    let header = 12 + 16 * tables;
    let mut out = bytes.get(face..face.checked_add(12)?)?.to_vec();
    let mut body: Vec<u8> = Vec::new();
    for table in 0..tables {
        let record = face.checked_add(12 + 16 * table)?;
        let tag_and_sum = bytes.get(record..record.checked_add(8)?)?;
        let start = be32(bytes, record + 8)?;
        let length = be32(bytes, record + 12)?;
        let data = bytes.get(start..start.checked_add(length)?)?;
        out.extend_from_slice(tag_and_sum);
        out.extend(
            u32::try_from(header.checked_add(body.len())?)
                .ok()?
                .to_be_bytes(),
        );
        out.extend(u32::try_from(length).ok()?.to_be_bytes());
        body.extend_from_slice(data);
        body.resize(body.len().next_multiple_of(4), 0);
        if body.len() > bytes.len() {
            return None;
        }
    }
    out.extend(body);
    Some(out)
}

/// The faces of a file that must be handed to the font system: those that
/// name a family the project lists (`listed`) and are not in the font
/// system yet (a name of the face is in `loaded`). `faces` is the family
/// names per face, with the face's index in the file. A single-face file is
/// handed over whole; a collection yields one standalone font per distinct
/// table directory (indices pointing at one directory are one face), at most
/// [`MAX_FACES_PER_COLLECTION`], and the cut fonts together add up to at most
/// `budget` bytes, checked as each is cut so nothing past it is allocated.
pub(super) fn faces_to_load(
    bytes: Vec<u8>,
    faces: &[(usize, Vec<String>)],
    listed: &dyn Fn(&[String]) -> bool,
    loaded: &[String],
    budget: u64,
) -> Result<Vec<FaceFile>, CutRefusal> {
    let is_loaded = |names: &[String]| {
        names.iter().any(|name| {
            loaded
                .iter()
                .any(|l| l.trim().eq_ignore_ascii_case(name.trim()))
        })
    };
    let wanted = faces
        .iter()
        .filter(|(_, names)| listed(names) && !is_loaded(names));
    if !is_collection(&bytes) {
        let mut names: Vec<String> = wanted.flat_map(|(_, names)| names.clone()).collect();
        names.sort();
        names.dedup();
        return Ok(if names.is_empty() {
            Vec::new()
        } else {
            vec![FaceFile {
                bytes,
                families: names,
            }]
        });
    }
    let mut seen = std::collections::HashSet::new();
    let mut cut = Vec::new();
    let mut spent = 0_u64;
    for (index, names) in wanted {
        let directory = be32(&bytes, 12 + 4 * index).ok_or(CutRefusal::Unreadable)?;
        if !seen.insert(directory) {
            continue;
        }
        if cut.len() >= MAX_FACES_PER_COLLECTION {
            return Err(CutRefusal::TooManyFaces);
        }
        let mut families = names.clone();
        families.sort();
        families.dedup();
        let face = single_face(&bytes, *index).ok_or(CutRefusal::Unreadable)?;
        spent = spent.saturating_add(face.len() as u64);
        if spent > budget {
            return Err(CutRefusal::OverBudget);
        }
        cut.push(FaceFile {
            bytes: face,
            families,
        });
    }
    Ok(cut)
}

/// The most faces cut out of one collection. A real collection holds a
/// family's few styles; a crafted one with many faces over shared tables
/// would otherwise cost a copy of the file per face.
pub(super) const MAX_FACES_PER_COLLECTION: usize = 16;

/// Why a collection's faces were not cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CutRefusal {
    /// A face cannot be cut out of the file.
    Unreadable,
    /// More faces than [`MAX_FACES_PER_COLLECTION`] are wanted.
    TooManyFaces,
    /// The cut faces add up to more than the project's font budget.
    OverBudget,
}

impl CutRefusal {
    /// The Messages words for the refusal.
    pub(super) fn why(self, max_total_bytes: u64) -> Translatable {
        match self {
            Self::Unreadable => Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_UNREADABLE),
            Self::TooManyFaces => Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_TOO_MANY_FACES)
                .arg("max", MAX_FACES_PER_COLLECTION),
            Self::OverBudget => Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_TOO_BIG)
                .arg("mib", max_total_bytes / (1024 * 1024)),
        }
    }
}
