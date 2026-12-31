//! Loading a font collection (`.ttc`) face by face (#3453). The font system
//! takes whole files, and a whole collection would register every family in
//! it, listed or not. So each face the project lists is cut out as a
//! standalone single-face font, and only those reach the font system.
//! Rules: `docs/PROJECT_TAB.md`, "Fonts".

use signex_i18n::{Translatable, ids};

use crate::fonts::project_fonts::{LoadedContent, LoadedFace};

/// The family names the font database registers, per face of `bytes`: the
/// faces it loads and the names it keeps for each, not one name per face,
/// read within the bounds board strings read them
/// ([`pcb_geom::font_system_families`], #4393). No face at all means the
/// bytes are not a font. Each face comes with its index in the file. A
/// collection whose header fails [`header_fits`] has no face. `Err` when a
/// face's name walk met a bound: the font system would register names
/// this read never saw, so the file is refused.
pub(super) fn registered_families(
    bytes: &[u8],
) -> Result<Vec<(usize, Vec<String>)>, pcb_geom::NamesCut> {
    if !header_fits(bytes) {
        return Ok(Vec::new());
    }
    let mut faces = Vec::new();
    for index in 0..pcb_geom::faces_in_file(bytes) {
        if let Some(names) = pcb_geom::font_system_families(bytes, index)? {
            faces.push((index as usize, names));
        }
    }
    Ok(faces)
}

/// Whether a file already in the font system lacks a family the project
/// lists for it: another project loaded a collection for other families, so
/// it is read again and the missing faces are loaded (#3453). Decided on the
/// names, not the extension: Add font file keeps the source's extension, so
/// a collection may be stored as `.ttf`.
pub(super) fn lacks_listed_face(listed: &[&str], content: &LoadedContent) -> bool {
    listed.iter().any(|family| {
        !content
            .families
            .iter()
            .any(|name| is_listed(&[*family], name))
    })
}

/// The bytes of the faces in `faces` that were cut out of a collection and
/// name a family in `listed`: what a project listing them is charged on top
/// of the file, whichever read cut them.
pub(super) fn listed_cut_bytes(faces: &[LoadedFace], listed: &[&str]) -> u64 {
    (faces.iter())
        .filter(|face| names_listed(&face.families, listed))
        .map(|face| face.cut_bytes)
        .sum()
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
    /// The family names the font database registers for the face; a file
    /// whose name walk met a bound is refused before any face is made.
    pub families: Vec<String>,
    /// The face's index in the file; 0 for a file handed over whole.
    pub index: usize,
}

/// Whether `bytes` is a collection: it starts with the `ttcf` tag.
pub(super) fn is_collection(bytes: &[u8]) -> bool {
    bytes.starts_with(b"ttcf")
}

/// The most entries a collection's header may list. Many entries may point
/// at one table directory (one face), so this sits above
/// [`MAX_FACES_PER_COLLECTION`], but the font database allocates and parses
/// one face per entry, so it is bounded all the same.
pub(super) const MAX_COLLECTION_ENTRIES: usize = 16 * MAX_FACES_PER_COLLECTION;

/// Whether a collection's header may reach the font database: its face count
/// (`numFonts`, a big-endian u32 at offset 8) has an offset for every face
/// in the file and is at most [`MAX_COLLECTION_ENTRIES`]. Bytes that are not
/// a collection pass.
pub(super) fn header_fits(bytes: &[u8]) -> bool {
    if !is_collection(bytes) {
        return true;
    }
    let Some(count) = be32(bytes, 8) else {
        return false;
    };
    pcb_geom::collection_offsets_fit(bytes) && count <= MAX_COLLECTION_ENTRIES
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
/// system yet (`loaded` holds the indices of the faces that are; tracked by
/// face, not by name, since faces may share a name). `faces` is the family
/// names per face, with the face's index in the file. A single-face file is
/// handed over whole; a collection yields one standalone font per distinct
/// table directory (indices pointing at one directory are one face), at most
/// [`MAX_FACES_PER_COLLECTION`], and the cut fonts together add up to at most
/// `budget` bytes. The budget is checked after each cut: the face that
/// crosses it is cut and dropped, and no face after it is cut.
pub(super) fn faces_to_load(
    bytes: Vec<u8>,
    faces: &[(usize, Vec<String>)],
    listed: &dyn Fn(&[String]) -> bool,
    loaded: &[usize],
    budget: u64,
) -> Result<Vec<FaceFile>, CutRefusal> {
    let wanted = faces.iter().filter(|(_, names)| listed(names));
    if !is_collection(&bytes) {
        let mut names: Vec<String> = (wanted.filter(|(index, _)| !loaded.contains(index)))
            .flat_map(|(_, names)| names.clone())
            .collect();
        names.sort();
        names.dedup();
        return Ok(if names.is_empty() {
            Vec::new()
        } else {
            vec![FaceFile {
                bytes,
                families: names,
                index: 0,
            }]
        });
    }
    let directory_of = |index: usize| be32(&bytes, 12usize.checked_add(index.checked_mul(4)?)?);
    // A loaded face covers every index that points at its directory.
    let mut seen: std::collections::HashSet<usize> = loaded
        .iter()
        .filter_map(|&index| directory_of(index))
        .collect();
    let mut cut = Vec::new();
    let mut spent = 0_u64;
    for (index, names) in wanted {
        let directory = directory_of(*index).ok_or(CutRefusal::Unreadable)?;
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
            index: *index,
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
