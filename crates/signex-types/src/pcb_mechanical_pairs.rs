//! Mechanical layer pairs (#4331): two mechanical layers whose content
//! swaps when a footprint changes side, such as an assembly layer for the
//! top with one for the bottom. Document data, saved in the `.snxpcb`
//! `[[extras.board.mechanical_pairs]]` with no new format token
//! (`format::mechanical_pairs`), and changed only through
//! `signex_engine::pcb::mechanical_pairs`, which leaves the parts already on
//! the board alone. See `docs/PCB_BOARD_OPTIONS.md`, "Mechanical layer pairs".

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::pcb_layer::{MechanicalLayer, PcbLayer};

/// Two different mechanical layers, the lower number first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MechanicalPair {
    first: MechanicalLayer,
    second: MechanicalLayer,
}

impl MechanicalPair {
    /// `None` when `a` and `b` are the same layer.
    pub fn new(a: MechanicalLayer, b: MechanicalLayer) -> Option<Self> {
        match a.cmp(&b) {
            std::cmp::Ordering::Less => Some(Self {
                first: a,
                second: b,
            }),
            std::cmp::Ordering::Greater => Some(Self {
                first: b,
                second: a,
            }),
            std::cmp::Ordering::Equal => None,
        }
    }

    /// The lower-numbered layer.
    pub fn first(self) -> MechanicalLayer {
        self.first
    }

    /// The higher-numbered layer.
    pub fn second(self) -> MechanicalLayer {
        self.second
    }

    /// The other layer of the pair, or `None` when `layer` is in neither.
    pub fn partner(self, layer: MechanicalLayer) -> Option<MechanicalLayer> {
        if layer == self.first {
            Some(self.second)
        } else if layer == self.second {
            Some(self.first)
        } else {
            None
        }
    }
}

/// Why a pair cannot be added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairRefusal {
    /// A number outside `1..=MechanicalLayer::MAX`.
    NotALayer(u8),
    /// A pair of one layer.
    SameLayer(MechanicalLayer),
    /// `layer` is already paired with `partner`.
    AlreadyPaired {
        layer: MechanicalLayer,
        partner: MechanicalLayer,
    },
}

impl fmt::Display for PairRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotALayer(n) => write!(
                f,
                "{n} is not a mechanical layer (1 to {})",
                MechanicalLayer::MAX
            ),
            Self::SameLayer(layer) => write!(
                f,
                "a pair needs two layers, not Mechanical{} twice",
                layer.index()
            ),
            Self::AlreadyPaired { layer, partner } => write!(
                f,
                "Mechanical{} is already paired with Mechanical{}",
                layer.index(),
                partner.index()
            ),
        }
    }
}

impl std::error::Error for PairRefusal {}

/// The pairs of a board, sorted, each layer in at most one pair.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(try_from = "Vec<(u8, u8)>", into = "Vec<(u8, u8)>")]
pub struct MechanicalPairs(Vec<MechanicalPair>);

impl MechanicalPairs {
    /// Pairs from layer numbers, refused at the first number that is not a
    /// mechanical layer, pair of one layer, or layer already paired.
    pub fn from_numbers(numbers: impl IntoIterator<Item = (u8, u8)>) -> Result<Self, PairRefusal> {
        numbers
            .into_iter()
            .try_fold(Self::default(), |pairs, (a, b)| {
                pairs.with_pair(layer(a)?, layer(b)?)
            })
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = MechanicalPair> + '_ {
        self.0.iter().copied()
    }

    /// The layer `layer` is paired with.
    pub fn partner(&self, layer: MechanicalLayer) -> Option<MechanicalLayer> {
        self.0.iter().find_map(|pair| pair.partner(layer))
    }

    /// These pairs and `a` with `b`. Asking for a pair already held changes
    /// nothing; a pair of one layer, or a layer already in another pair, is
    /// refused.
    pub fn with_pair(&self, a: MechanicalLayer, b: MechanicalLayer) -> Result<Self, PairRefusal> {
        let pair = MechanicalPair::new(a, b).ok_or(PairRefusal::SameLayer(a))?;
        if self.0.contains(&pair) {
            return Ok(self.clone());
        }
        for layer in [a, b] {
            if let Some(partner) = self.partner(layer) {
                return Err(PairRefusal::AlreadyPaired { layer, partner });
            }
        }
        let mut pairs = self.0.clone();
        pairs.push(pair);
        pairs.sort();
        Ok(Self(pairs))
    }

    /// These pairs without the one holding `layer`; the same when it is in
    /// none.
    pub fn without(&self, layer: MechanicalLayer) -> Self {
        Self(
            self.0
                .iter()
                .copied()
                .filter(|pair| pair.partner(layer).is_none())
                .collect(),
        )
    }

    /// `layer` on the other face of the board: a paired mechanical layer
    /// becomes its partner, an unpaired one stays, and every other layer
    /// flips as [`PcbLayer::flipped`] does.
    pub fn flip(&self, layer: PcbLayer) -> PcbLayer {
        match layer {
            PcbLayer::Mechanical(m) => self.partner(m).map_or(layer, PcbLayer::Mechanical),
            other => other.flipped(),
        }
    }
}

fn layer(number: u8) -> Result<MechanicalLayer, PairRefusal> {
    MechanicalLayer::new(number).ok_or(PairRefusal::NotALayer(number))
}

impl TryFrom<Vec<(u8, u8)>> for MechanicalPairs {
    type Error = PairRefusal;

    fn try_from(numbers: Vec<(u8, u8)>) -> Result<Self, PairRefusal> {
        Self::from_numbers(numbers)
    }
}

impl From<MechanicalPairs> for Vec<(u8, u8)> {
    fn from(pairs: MechanicalPairs) -> Self {
        pairs
            .iter()
            .map(|pair| (pair.first.index(), pair.second.index()))
            .collect()
    }
}

#[cfg(test)]
#[path = "pcb_mechanical_pairs_tests.rs"]
mod tests;
