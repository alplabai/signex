//! The answer of `set_mechanical_pair` (#4331): the board's mechanical
//! layer pairs after the edit.

use schemars::JsonSchema;
use serde::Serialize;
use signex_types::pcb_mechanical_pairs::MechanicalPairs;

/// A board's mechanical layer pairs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MechanicalPairsReply {
    /// The board's file.
    pub document: String,
    /// Every pair, in layer order.
    pub pairs: Vec<MechanicalPairRow>,
    /// The parts on the bottom with a drawing on a layer whose partner this
    /// edit changed (paired anew, paired with another layer, or left
    /// without its partner), in board order. They are left as they are (the
    /// pairs apply to parts flipped afterwards). One may be right already;
    /// if its drawing is on the wrong layer, move it to the other layer of
    /// the pair it had. Flipping it does not repair it: two flips bring it
    /// back.
    pub bottom_parts_left: Vec<MechanicalPairPart>,
}

/// A part a change of the pairs left alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MechanicalPairPart {
    /// The footprint's id.
    pub id: String,
    /// Its designator.
    pub reference: String,
}

/// One pair, as mechanical layer numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MechanicalPairRow {
    /// The lower-numbered layer.
    pub first: u8,
    /// The higher-numbered layer.
    pub second: u8,
}

impl MechanicalPairsReply {
    pub fn new(document: String, pairs: &MechanicalPairs) -> Self {
        Self {
            document,
            pairs: pairs
                .iter()
                .map(|pair| MechanicalPairRow {
                    first: pair.first().index(),
                    second: pair.second().index(),
                })
                .collect(),
            bottom_parts_left: Vec::new(),
        }
    }

    /// This reply naming `parts` as the bottom parts left alone.
    #[must_use]
    pub fn with_bottom_parts_left(mut self, parts: Vec<MechanicalPairPart>) -> Self {
        self.bottom_parts_left = parts;
        self
    }
}
