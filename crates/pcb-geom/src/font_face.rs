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

/// How many faces `bytes` holds by its header: a collection's count, else 1.
pub fn faces_in_file(bytes: &[u8]) -> u32 {
    ttf_parser::fonts_in_collection(bytes).unwrap_or(1)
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

/// What [`bounded_family_names`] read of a face's family records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoundedNames {
    /// The distinct names, in the order of their first record.
    pub names: Vec<String>,
    /// The place in `names` of the name the first US English record gave.
    pub first_us_english: Option<usize>,
    /// The walk met a bound: a record of a counted id was over
    /// [`MAX_NAME_RECORD_BYTES`], or records were left after the
    /// [`MAX_NAME_RECORDS`]th one or the [`MAX_FAMILY_NAMES`]th name. A
    /// reader that registers the names refuses such a face, since the font
    /// system would register names it never saw (#4393); board strings,
    /// which register nothing, read as far as the bound.
    pub cut: bool,
}

/// The family names a face's `names` give, read within the bounds every
/// reader of a project's font file shares (#4383, #4393): of the records
/// whose name id is in `ids`, only those of at most
/// [`MAX_NAME_RECORD_BYTES`] are looked at, at most [`MAX_NAME_RECORDS`] of
/// them, and the walk stops at [`MAX_FAMILY_NAMES`] distinct names. Each
/// reader decodes a record its own way (`decode`; `None` skips it), so it
/// keeps its own rule of which records count.
pub fn bounded_family_names<'a>(
    names: ttf_parser::name::Names<'a>,
    ids: &[u16],
    mut decode: impl FnMut(&ttf_parser::name::Name<'a>) -> Option<String>,
) -> BoundedNames {
    let mut read = BoundedNames::default();
    let mut records = 0;
    for record in (names.into_iter()).filter(|record| ids.contains(&record.name_id)) {
        if record.name.len() > MAX_NAME_RECORD_BYTES {
            read.cut = true;
            continue;
        }
        if records == MAX_NAME_RECORDS || read.names.len() == MAX_FAMILY_NAMES {
            read.cut = true;
            break;
        }
        records += 1;
        let Some(name) = decode(&record) else {
            continue;
        };
        let at = match read.names.iter().position(|known| *known == name) {
            Some(at) => at,
            None => {
                read.names.push(name);
                read.names.len() - 1
            }
        };
        if read.first_us_english.is_none() && is_us_english(&record) {
            read.first_us_english = Some(at);
        }
    }
    read
}

/// A face whose family records met a bound ([`BoundedNames::cut`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamesCut;

/// The family names face `index` of `bytes` registers with the font
/// system's font database, read by its rule (fontdb 0.24,
/// `parse_face_info`) within the shared bounds: the typographic family
/// names, or the family names when it has none; Unicode records, and the
/// first Mac Roman one when no name is in US English; the name of the
/// first US English record first. `None` when the database loads no such
/// face: it is no font, or has no family name or no readable PostScript
/// name. `Err` when a walk the rule needs met a bound (#4393).
pub fn font_system_families(bytes: &[u8], index: u32) -> Result<Option<Vec<String>>, NamesCut> {
    use ttf_parser::name_id::{FAMILY, POST_SCRIPT_NAME, TYPOGRAPHIC_FAMILY};

    if !collection_offsets_fit(bytes) {
        return Ok(None);
    }
    let Ok(face) = ttf_parser::RawFace::parse(bytes, index) else {
        return Ok(None);
    };
    let table = face.table(ttf_parser::Tag::from_bytes(b"name"));
    let Some(table) = table.and_then(ttf_parser::name::Table::parse) else {
        return Ok(None);
    };
    let names = table.names;
    let mut families = font_system_names(names, TYPOGRAPHIC_FAMILY)?;
    if families.names.is_empty() {
        families = font_system_names(names, FAMILY)?;
    }
    if families.names.is_empty() {
        return Ok(None);
    }
    if let Some(at) = families.first_us_english {
        families.names.swap(0, at);
    }
    // As the database's: a search that allocates nothing and decodes the
    // one record it finds.
    let post_script =
        (names.into_iter()).find(|name| name.name_id == POST_SCRIPT_NAME && is_supported(name));
    if post_script.as_ref().and_then(decode).is_none() {
        return Ok(None);
    }
    Ok(Some(families.names))
}

/// The names of `id` by the font database's rule: its Unicode records, and
/// when none is in US English the first Mac Roman record too.
fn font_system_names(
    names: ttf_parser::name::Names<'_>,
    id: u16,
) -> Result<BoundedNames, NamesCut> {
    let unicode = |name: &ttf_parser::name::Name<'_>| {
        if name.is_unicode() {
            name.to_string()
        } else {
            None
        }
    };
    let mut read = bounded_family_names(names, &[id], unicode);
    if read.cut {
        return Err(NamesCut);
    }
    if read.first_us_english.is_none()
        && let Some(mac) = first_mac_roman(names, id)?
    {
        let at = match read.names.iter().position(|known| *known == mac.0) {
            Some(at) => at,
            None if read.names.len() == MAX_FAMILY_NAMES => return Err(NamesCut),
            None => {
                read.names.push(mac.0);
                read.names.len() - 1
            }
        };
        if mac.1 {
            read.first_us_english = Some(at);
        }
    }
    Ok(read)
}

/// The first Mac Roman record of `id`, decoded, and whether it is in US
/// English. Looked for among the first [`MAX_NAME_RECORDS`] records of the
/// id; one past them, or over [`MAX_NAME_RECORD_BYTES`], cuts the walk.
fn first_mac_roman(
    names: ttf_parser::name::Names<'_>,
    id: u16,
) -> Result<Option<(String, bool)>, NamesCut> {
    let records = (names.into_iter()).filter(|record| record.name_id == id);
    for (seen, record) in records.enumerate() {
        if seen == MAX_NAME_RECORDS {
            return Err(NamesCut);
        }
        if !is_mac_roman(&record) {
            continue;
        }
        if record.name.len() > MAX_NAME_RECORD_BYTES {
            return Err(NamesCut);
        }
        return Ok(Some((mac_roman(record.name), is_us_english(&record))));
    }
    Ok(None)
}

fn is_us_english(record: &ttf_parser::name::Name<'_>) -> bool {
    record.language() == ttf_parser::Language::English_UnitedStates
}

fn is_mac_roman(name: &ttf_parser::name::Name<'_>) -> bool {
    name.platform_id == ttf_parser::PlatformId::Macintosh && name.encoding_id == 0
}

fn is_supported(name: &ttf_parser::name::Name<'_>) -> bool {
    name.is_unicode() || is_mac_roman(name)
}

/// The record's text: UTF-16 for a Unicode record, Mac Roman as the font
/// database maps it for a Mac Roman one.
fn decode(name: &ttf_parser::name::Name<'_>) -> Option<String> {
    if name.is_unicode() {
        return name.to_string();
    }
    is_mac_roman(name).then(|| mac_roman(name.name))
}

/// Mac Roman text. The font database maps the bytes 0x11 to 0x14 to the
/// key symbols they stand for, where the standard table keeps them as
/// control characters.
fn mac_roman(bytes: &[u8]) -> String {
    let (text, _) = encoding_rs::MACINTOSH.decode_without_bom_handling(bytes);
    (text.chars())
        .map(|c| match c {
            '\u{11}' => '\u{2318}',
            '\u{12}' => '\u{21E7}',
            '\u{13}' => '\u{2325}',
            '\u{14}' => '\u{2303}',
            other => other,
        })
        .collect()
}

#[cfg(test)]
#[path = "font_face_names_tests.rs"]
mod names_tests;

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
