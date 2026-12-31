//! Opening a face of a font file nobody vetted (#4383): a project's font
//! may come with someone else's project, so its header is checked before
//! the font parser reads it.

/// Whether every face offset a collection header counts lies in `bytes`:
/// the `numFonts` (a big-endian u32 at offset 8 of a `ttcf` file) times four
/// bytes fit after the 12-byte header. Bytes that are not a collection pass.
/// The font parser reads the whole offset array before it picks one face,
/// and a count past the file breaks its range checks.
pub fn collection_offsets_fit(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"ttcf") {
        return true;
    }
    let Some(&[a, b, c, d]) = bytes.get(8..12) else {
        return false;
    };
    let count = u64::from(u32::from_be_bytes([a, b, c, d]));
    let room = (bytes.len() as u64).saturating_sub(12);
    count.saturating_mul(4) <= room
}

/// Face `index` of `bytes`; `None` for bytes that are no font, and for a
/// collection whose header counts more faces than the file holds.
pub(crate) fn parse_face(bytes: &[u8], index: u32) -> Option<ttf_parser::Face<'_>> {
    if !collection_offsets_fit(bytes) {
        return None;
    }
    ttf_parser::Face::parse(bytes, index).ok()
}

/// The longest family name record read, bytes (UTF-16: 128 characters).
pub const MAX_NAME_RECORD_BYTES: usize = 256;
/// The family name records read per face.
pub const MAX_NAME_RECORDS: usize = 256;
/// The distinct family names kept per face.
pub const MAX_FAMILY_NAMES: usize = 32;

/// One family name a face registers, as [`bounded_family_names`] keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyName {
    pub name: String,
    /// One of the records giving the name is in US English.
    pub is_us_english: bool,
}

/// The family names a face's `names` give, read within the bounds every
/// reader of a project's font file shares (#4383, #4393): of the records
/// whose name id is in `ids`, only those of at most
/// [`MAX_NAME_RECORD_BYTES`] are looked at, at most [`MAX_NAME_RECORDS`] of
/// them, and the walk stops at [`MAX_FAMILY_NAMES`] distinct names. Each
/// reader decodes a record its own way (`decode`; `None` skips it), so it
/// keeps its own rule of which records count. Names keep the order of
/// their first record.
pub fn bounded_family_names<'a>(
    names: ttf_parser::name::Names<'a>,
    ids: &[u16],
    mut decode: impl FnMut(&ttf_parser::name::Name<'a>) -> Option<String>,
) -> Vec<FamilyName> {
    let records = (names.into_iter())
        .filter(|record| ids.contains(&record.name_id))
        .filter(|record| record.name.len() <= MAX_NAME_RECORD_BYTES)
        .take(MAX_NAME_RECORDS);
    let mut kept: Vec<FamilyName> = Vec::new();
    for record in records {
        let Some(name) = decode(&record) else {
            continue;
        };
        let is_us_english = record.language() == ttf_parser::Language::English_UnitedStates;
        match kept.iter_mut().find(|known| known.name == name) {
            Some(known) => known.is_us_english |= is_us_english,
            None => kept.push(FamilyName {
                name,
                is_us_english,
            }),
        }
        if kept.len() >= MAX_FAMILY_NAMES {
            break;
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `ttcf` header counting u32::MAX faces in a 12-byte file.
    const CRAFTED: [u8; 12] = [
        0x74, 0x74, 0x63, 0x66, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
    ];

    #[test]
    fn a_collection_counting_more_faces_than_it_holds_is_not_parsed() {
        assert!(!collection_offsets_fit(&CRAFTED));
        assert!(parse_face(&CRAFTED, 0).is_none());
        assert!(parse_face(&CRAFTED, 1).is_none());
        // Cut short before the count: no count, no faces.
        assert!(!collection_offsets_fit(&CRAFTED[..10]));
    }

    #[test]
    fn a_count_the_file_holds_and_plain_bytes_pass() {
        let mut two = CRAFTED.to_vec();
        two[8..12].copy_from_slice(&2u32.to_be_bytes());
        assert!(!collection_offsets_fit(&two), "no room for the offsets yet");
        two.extend_from_slice(&[0; 8]);
        assert!(collection_offsets_fit(&two));
        assert!(collection_offsets_fit(b"not a collection"));
        assert!(collection_offsets_fit(&[]));
    }
}
