//! The weight a family really holds (#4403 review).
//!
//! The shaper keeps a requested weight only when the family has a face of
//! it; asked for bold in a family with no bold face (a Regular and Medium
//! family, a project font that is a single Regular file), it leaves the
//! family for a system face, so the text draws and measures in another
//! typeface on each machine. Asking for the nearest weight the family holds
//! keeps the text in its family, as board strings already do (#4395).

use cryoglyph::fontdb;

use crate::primitive::text::TextItem;

/// The weight of `family` nearest to `asked`, among its faces of the asked
/// slant when it has any, else among all its faces. A tie goes to the
/// heavier face. `None` when `db` holds no face of `family`: the shaper's
/// own fallback then applies, as for any family that is not installed.
pub fn held_weight(
    db: &fontdb::Database,
    family: &str,
    italic: bool,
    asked: fontdb::Weight,
) -> Option<fontdb::Weight> {
    let faces: Vec<&fontdb::FaceInfo> = db
        .faces()
        .filter(|face| (face.families.iter()).any(|(name, _)| name.eq_ignore_ascii_case(family)))
        .collect();
    let slanted = |face: &&fontdb::FaceInfo| (face.style != fontdb::Style::Normal) == italic;
    let same_slant: Vec<&fontdb::FaceInfo> = faces.iter().copied().filter(slanted).collect();
    let pool = if same_slant.is_empty() {
        faces
    } else {
        same_slant
    };
    pool.iter()
        .map(|face| face.weight)
        .min_by_key(|weight| (weight.0.abs_diff(asked.0), u16::MAX - weight.0))
}

/// `item`'s shaping attributes, with a bold item asking for the weight
/// nearest bold that its family holds in `db`.
pub fn held_attrs<'a>(
    db: &fontdb::Database,
    item: &'a TextItem,
    family: &'a str,
) -> cryoglyph::Attrs<'a> {
    let attrs = super::text::attrs_for_item(item, family);
    if !item.bold {
        return attrs;
    }
    match held_weight(
        db,
        item.family_or(family),
        item.italic,
        fontdb::Weight::BOLD,
    ) {
        Some(weight) => attrs.weight(weight),
        None => attrs,
    }
}

#[cfg(test)]
#[path = "held_weight_tests.rs"]
mod tests;
