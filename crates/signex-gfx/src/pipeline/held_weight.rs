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
/// slant when it has any, else among all its faces. A variable face holds
/// every weight of its `wght` axis, a static face only its own. A tie goes
/// to the heavier weight. `None` when `db` holds no face of `family`: the
/// shaper's own fallback then applies, as for any family not installed.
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
        .map(|face| {
            let (lightest, heaviest) = weight_range(db, face);
            fontdb::Weight(asked.0.clamp(lightest, heaviest))
        })
        .min_by_key(|weight| (weight.0.abs_diff(asked.0), u16::MAX - weight.0))
}

/// The lightest and heaviest weight `face` draws: the span of its `wght`
/// axis for a variable face, else its one weight. The OS/2 weight of a
/// variable face names only its default instance.
fn weight_range(db: &fontdb::Database, face: &fontdb::FaceInfo) -> (u16, u16) {
    let own = (face.weight.0, face.weight.0);
    let axis = db.with_face_data(face.id, |data, index| {
        let parsed = ttf_parser::Face::parse(data, index).ok()?;
        let wght = ttf_parser::Tag::from_bytes(b"wght");
        (parsed.variation_axes().into_iter()).find(|axis| axis.tag == wght)
    });
    let Some(axis) = axis.flatten() else {
        return own;
    };
    let weight = |value: f32| value.round().clamp(1.0, 1000.0) as u16;
    let (lightest, heaviest) = (weight(axis.min_value), weight(axis.max_value));
    if lightest > heaviest {
        return own;
    }
    (lightest, heaviest)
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
