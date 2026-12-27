//! A land's pads by number and place (#4244): what makes two lands the same
//! copper. The places are in the footprint's own frame, as a board stores
//! them, keyed to the micrometre (`Point::um_key`), so the part's rotation
//! and side do not matter. Pad size, shape and rotation are not compared.
//! DRC's old mirrored stock lands and Update PCB's "pads move" both read
//! this one comparison.

use std::collections::BTreeMap;

use crate::pcb::{Pad, Point};

/// Each pad number of a land with the places of its pads, sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PadPlaces(BTreeMap<String, Vec<(i64, i64)>>);

impl PadPlaces {
    /// The places of `pads`, each under its number.
    pub fn of(pads: &[Pad]) -> Self {
        Self::from_places(pads.iter().map(|pad| (pad.number.as_str(), pad.position)))
    }

    /// The places of `(number, place)` pairs; a number given twice holds
    /// both places.
    pub fn from_places<'a>(places: impl IntoIterator<Item = (&'a str, Point)>) -> Self {
        let mut by_number: BTreeMap<String, Vec<(i64, i64)>> = BTreeMap::new();
        for (number, at) in places {
            by_number
                .entry(number.to_string())
                .or_default()
                .push(at.um_key());
        }
        for keys in by_number.values_mut() {
            keys.sort_unstable();
        }
        Self(by_number)
    }

    /// How many pad numbers differ between `self` and `other`: a number at
    /// another place (or another set of places), or on one side only (a pad
    /// added or removed). Zero when the two lands are the same copper.
    pub fn moved_numbers(&self, other: &Self) -> usize {
        let changed = (self.0.iter()).filter(|(number, keys)| other.0.get(*number) != Some(*keys));
        let added = (other.0.keys()).filter(|number| !self.0.contains_key(*number));
        changed.count() + added.count()
    }
}

#[cfg(test)]
#[path = "pcb_pad_places_tests.rs"]
mod tests;
