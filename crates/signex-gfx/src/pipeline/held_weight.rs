//! The weight a family really holds (#4403 review).
//!
//! The shaper keeps a requested weight only when the family has a face of
//! it; asked for bold in a family with no bold face (a Regular and Medium
//! family, a project font that is a single Regular file), it leaves the
//! family for a system face, so the text draws and measures in another
//! typeface on each machine. Asking for the nearest weight the family holds
//! keeps the text in its family, as board strings already do (#4395).

use std::collections::HashMap;

use cryoglyph::fontdb;

use crate::primitive::text::TextItem;

/// The weight span of each face read so far, so a face's file is opened and
/// parsed once, not on every shaping miss. Keyed by face id, which names one
/// face for a database's whole life; cleared when the database's face count
/// changes, as the shaping cache is, so a caller handed another database
/// starts over.
#[derive(Debug, Default)]
pub struct WeightRanges {
    by_face: HashMap<fontdb::ID, (u16, u16)>,
    faces: usize,
    /// Face reads made, for the tests.
    #[cfg(test)]
    reads: usize,
}

impl WeightRanges {
    fn range(&mut self, db: &fontdb::Database, face: &fontdb::FaceInfo) -> (u16, u16) {
        if let Some(&range) = self.by_face.get(&face.id) {
            return range;
        }
        #[cfg(test)]
        {
            self.reads += 1;
        }
        let range = read_weight_range(db, face);
        self.by_face.insert(face.id, range);
        range
    }

    fn follow(&mut self, db: &fontdb::Database) {
        if db.len() != self.faces {
            self.by_face.clear();
            self.faces = db.len();
        }
    }
}

/// The weight of `family` nearest to `asked`, among its faces of the asked
/// slant when it has any, else among all its faces. A variable face holds
/// every weight of its `wght` axis, a static face only its own. A tie goes
/// to the heavier weight. `None` when `db` holds no face of `family`: the
/// shaper's own fallback then applies, as for any family not installed.
pub fn held_weight(
    db: &fontdb::Database,
    ranges: &mut WeightRanges,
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
    // A face of the asked weight holds it, whether static or variable: no
    // face is read.
    if pool.iter().any(|face| face.weight == asked) {
        return Some(asked);
    }
    ranges.follow(db);
    pool.iter()
        .map(|face| {
            let (lightest, heaviest) = ranges.range(db, face);
            fontdb::Weight(asked.0.clamp(lightest, heaviest))
        })
        .min_by_key(|weight| (weight.0.abs_diff(asked.0), u16::MAX - weight.0))
}

/// The lightest and heaviest weight `face` draws: the span of its `wght`
/// axis for a variable face, else its one weight. The OS/2 weight of a
/// variable face names only its default instance.
fn read_weight_range(db: &fontdb::Database, face: &fontdb::FaceInfo) -> (u16, u16) {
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
    ranges: &mut WeightRanges,
    item: &'a TextItem,
    family: &'a str,
) -> cryoglyph::Attrs<'a> {
    let attrs = super::text::attrs_for_item(item, family);
    if !item.bold {
        return attrs;
    }
    match held_weight(
        db,
        ranges,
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
