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
        }
    }
}
