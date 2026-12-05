//! Loading a font collection (`.ttc`) face by face (#3453). The font system
//! takes whole files, and a whole collection would register every family in
//! it, listed or not. So each face the project lists is cut out as a
//! standalone single-face font, and only those reach the font system.
//! Rules: `docs/PROJECT_TAB.md`, "Fonts".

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
        out.extend(u32::try_from(header.checked_add(body.len())?).ok()?.to_be_bytes());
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
/// handed over whole; a collection yields one standalone font per face.
/// `None` when a face cannot be cut out.
pub(super) fn faces_to_load(
    bytes: Vec<u8>,
    faces: &[(usize, Vec<String>)],
    listed: &dyn Fn(&[String]) -> bool,
    loaded: &[String],
) -> Option<Vec<FaceFile>> {
    let is_loaded = |names: &[String]| {
        names
            .iter()
            .any(|name| loaded.iter().any(|l| l.trim().eq_ignore_ascii_case(name.trim())))
    };
    let wanted = faces
        .iter()
        .filter(|(_, names)| listed(names) && !is_loaded(names));
    if !is_collection(&bytes) {
        let mut names: Vec<String> = wanted.flat_map(|(_, names)| names.clone()).collect();
        names.sort();
        names.dedup();
        return Some(if names.is_empty() {
            Vec::new()
        } else {
            vec![FaceFile {
                bytes,
                families: names,
            }]
        });
    }
    wanted
        .map(|(index, names)| {
            let mut families = names.clone();
            families.sort();
            families.dedup();
            single_face(&bytes, *index).map(|bytes| FaceFile { bytes, families })
        })
        .collect()
}
