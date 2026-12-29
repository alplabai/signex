//! `[[extras.board.mechanical_pairs]]` of a `.snxpcb` (#4331): the board's
//! mechanical layer pairs, each two layer numbers, held in the model by
//! `BoardOptions::mechanical_pairs`. Written only when the board has one.
//! They need no new format token: a build that does not know the key keeps
//! it among the `[extras.board]` keys it does not recognise and writes it
//! back on save, so the pairs survive it (it flips without them).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::FormatError;
use crate::pcb_layer::MechanicalLayer;
use crate::pcb_mechanical_pairs::{MechanicalPairs, PairRefusal};
use crate::pcb_options::BoardOptions;

const BLOCK: &str = "extras.board.mechanical_pairs";

/// One pair as stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(in crate::format) struct MechanicalPairRaw {
    first: u8,
    second: u8,
    /// Keys this build does not know: they refuse the board (as a room's
    /// do, #4209), since a save would drop them.
    #[serde(default, flatten, skip_serializing)]
    unknown: BTreeMap<String, toml::Value>,
}

/// Put the pairs of the file into `options`. A number that is not a
/// mechanical layer, a pair of one layer, a layer in two pairs or a key this
/// build does not know refuses the file, naming the row; from a newer minor
/// (the board opens read-only) an unknown key is let through.
pub(in crate::format) fn read_into(
    options: &mut BoardOptions,
    raw: Vec<MechanicalPairRaw>,
    from_newer_minor: bool,
) -> Result<(), FormatError> {
    options.mechanical_pairs = raw.into_iter().enumerate().try_fold(
        MechanicalPairs::default(),
        |pairs, (row, pair)| {
            if let Some(key) = pair.unknown.keys().next().filter(|_| !from_newer_minor) {
                let message = format!(
                    "the pair holds the key {key:?}, which this build does not know; the \
                     board is not read, so no save can drop it"
                );
                return Err(refused(row, key, message));
            }
            let a = layer(row, "first", pair.first)?;
            let b = layer(row, "second", pair.second)?;
            pairs.with_pair(a, b).map_err(|refusal| {
                let field = match refusal {
                    PairRefusal::AlreadyPaired { layer, .. } if layer == b && a != b => "second",
                    _ => "first",
                };
                refused(row, field, refusal.to_string())
            })
        },
    )?;
    Ok(())
}

fn layer(row: usize, field: &str, number: u8) -> Result<MechanicalLayer, FormatError> {
    MechanicalLayer::new(number)
        .ok_or_else(|| refused(row, field, PairRefusal::NotALayer(number).to_string()))
}

fn refused(row: usize, field: &str, message: String) -> FormatError {
    FormatError::TsvFieldParse {
        block: BLOCK.to_string(),
        row,
        field: field.to_string(),
        message,
    }
}

/// The pairs as stored, lower layer first, in layer order.
pub(in crate::format) fn write(pairs: &MechanicalPairs) -> Vec<MechanicalPairRaw> {
    pairs
        .iter()
        .map(|pair| MechanicalPairRaw {
            first: pair.first().index(),
            second: pair.second().index(),
            unknown: BTreeMap::new(),
        })
        .collect()
}
