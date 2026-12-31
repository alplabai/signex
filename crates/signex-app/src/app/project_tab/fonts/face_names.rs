//! The family names a project font file registers, read the way the font
//! database reads them, within the bounds board strings read them (#4393).
//! The font database walks every name record of a file it is handed; the
//! fonts tab judges a file before that, so it reads the records itself
//! through `pcb_geom::bounded_family_names` and keeps the database's rule
//! of which records count. Rules: `docs/PROJECT_TAB.md`, "Fonts".

use pcb_geom::FamilyName;
use ttf_parser::PlatformId;
use ttf_parser::name::{Name, Names};
use ttf_parser::name_id::{FAMILY, POST_SCRIPT_NAME, TYPOGRAPHIC_FAMILY};

/// The family names face `index` of `bytes` registers with the font
/// database, a US English one first. `None` when the database loads no
/// such face: the bytes are no font there, or the face has no family name
/// or no readable PostScript name. Its typographic family names count, or
/// its family names when it has none; Unicode records, and one Mac Roman
/// record when no name is in US English.
pub(super) fn face_families(bytes: &[u8], index: u32) -> Option<Vec<String>> {
    let face = ttf_parser::RawFace::parse(bytes, index).ok()?;
    let table = face.table(ttf_parser::Tag::from_bytes(b"name"))?;
    let names = ttf_parser::name::Table::parse(table)?.names;
    let mut families = families_of(names, TYPOGRAPHIC_FAMILY);
    if families.is_empty() {
        families = families_of(names, FAMILY);
    }
    if let Some(at) = families.iter().position(|family| family.is_us_english) {
        families.swap(0, at);
    }
    if families.is_empty() {
        return None;
    }
    let post_script =
        (names.into_iter()).find(|name| name.name_id == POST_SCRIPT_NAME && is_supported(name))?;
    decode(&post_script)?;
    Some(families.into_iter().map(|family| family.name).collect())
}

/// The names of `id`: its Unicode records, and when none is in US English
/// the first Mac Roman one too.
fn families_of(names: Names<'_>, id: u16) -> Vec<FamilyName> {
    let unicode = |name: &Name<'_>| name.is_unicode().then(|| decode(name)).flatten();
    let mut families = pcb_geom::bounded_family_names(names, &[id], unicode);
    if !families.iter().any(|family| family.is_us_english) {
        let mac = |name: &Name<'_>| is_mac_roman(name).then(|| decode(name)).flatten();
        families.extend(
            pcb_geom::bounded_family_names(names, &[id], mac)
                .into_iter()
                .next(),
        );
    }
    families
}

fn is_mac_roman(name: &Name<'_>) -> bool {
    name.platform_id == PlatformId::Macintosh && name.encoding_id == 0
}

fn is_supported(name: &Name<'_>) -> bool {
    name.is_unicode() || is_mac_roman(name)
}

/// The record's text: UTF-16 for a Unicode record, Mac Roman as the font
/// database maps it for a Mac Roman one.
fn decode(name: &Name<'_>) -> Option<String> {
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
#[path = "face_names_tests.rs"]
mod tests;
