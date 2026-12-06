//! Removed pad shapes (#3499): the copper layers on which Remove Unused Pad
//! Shapes took the ring off a via or a through-hole pad. The plated hole
//! stays. The list holds copper layer tokens (`Inner1Copper`) and is saved
//! in the optional `removed_rings` via and pad column (`snxpcb/1.21`).
//! [`removed_rings_fault`] is the one rule for what a list may hold, read
//! by the file reader and writer and by the board command alike. A copper
//! token outside the item's span or naming a layer the board lacks is
//! stale, not malformed: it is kept as it is and has no effect
//! ([`Via::effective_rings`], [`Pad::effective_rings`]).

use crate::format::{parse_pcb_layer, pcb_layer_token};
use crate::pcb::{Pad, PadType, PcbBoard, Via, ViaType};
use crate::pcb_layer::{CopperLayer, PcbLayer};

/// The copper layers an item has a ring on that can be removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingSpan {
    /// None: a surface or unplated pad, or a via whose span names no copper.
    Empty,
    /// Every copper layer from the first to the second, both included.
    Between(CopperLayer, CopperLayer),
}

impl RingSpan {
    pub fn contains(self, layer: CopperLayer) -> bool {
        match self {
            Self::Empty => false,
            Self::Between(top, bottom) => (top..=bottom).contains(&layer),
        }
    }
}

/// Why a removed-ring list cannot be stored.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RemovedRingsFault {
    #[error("{0:?} is not a copper layer")]
    NotCopper(String),
    #[error("{0} is not on a copper layer this item spans or the board has")]
    OutsideSpan(String),
    #[error("{0} is listed twice")]
    Repeated(String),
    /// A pad loses inner rings only: without its outer ring the mask and
    /// paste would open over a bare hole.
    #[error("{0} is an outer layer: a pad keeps its outer rings")]
    OuterOnPad(String),
}

/// The first token of `rings` on an outer layer that `held` does not hold
/// already: what a pad may not newly take (a stale one the file kept stays).
pub fn new_outer_pad_token<'a>(rings: &'a [String], held: &[String]) -> Option<&'a String> {
    rings.iter().find(|token| {
        !held.contains(token)
            && parse_pcb_layer(token)
                .and_then(PcbLayer::copper)
                .is_some_and(|layer| !matches!(layer, CopperLayer::Inner(_)))
    })
}

/// [`new_outer_pad_token`] as a fault.
pub fn outer_pad_fault(rings: &[String], held: &[String]) -> Option<RemovedRingsFault> {
    new_outer_pad_token(rings, held).map(|token| RemovedRingsFault::OuterOnPad(token.clone()))
}

/// The first reason `rings` cannot be stored; `None` for a list of
/// distinct copper layer tokens. Where the layers lie is not read: a token
/// outside the item's span is stale and kept (DECISIONS 2026-12-06).
pub fn removed_rings_fault(rings: &[String]) -> Option<RemovedRingsFault> {
    let mut seen: Vec<CopperLayer> = Vec::with_capacity(rings.len());
    for token in rings {
        let Some(layer) = parse_pcb_layer(token).and_then(PcbLayer::copper) else {
            return Some(RemovedRingsFault::NotCopper(token.clone()));
        };
        if seen.contains(&layer) {
            return Some(RemovedRingsFault::Repeated(token.clone()));
        }
        seen.push(layer);
    }
    None
}

/// The tokens of `layers`, top to bottom and each once: the order the
/// board tools store.
pub fn ring_tokens(layers: impl IntoIterator<Item = CopperLayer>) -> Vec<String> {
    let mut layers: Vec<CopperLayer> = layers.into_iter().collect();
    layers.sort_unstable();
    layers.dedup();
    layers
        .into_iter()
        .map(|layer| pcb_layer_token(PcbLayer::Copper(layer)))
        .collect()
}

/// Keeps only the tokens of `rings` that name one of `copper`: a paste onto
/// another board drops the rings of layers that board does not have
/// (#3499). A token that is not copper is dropped too.
pub fn retain_on(rings: &mut Vec<String>, copper: &[CopperLayer]) {
    rings.retain(|token| {
        parse_pcb_layer(token)
            .and_then(PcbLayer::copper)
            .is_some_and(|layer| copper.contains(&layer))
    });
}

/// The copper layers a list names; a token that is not copper is skipped.
pub fn ring_layers(rings: &[String]) -> Vec<CopperLayer> {
    rings
        .iter()
        .filter_map(|token| parse_pcb_layer(token).and_then(PcbLayer::copper))
        .collect()
}

impl Via {
    /// A through via spans every copper layer; a blind or micro via the
    /// layers between the outermost ones it names.
    pub fn ring_span(&self) -> RingSpan {
        if self.via_type == ViaType::Through {
            return RingSpan::Between(CopperLayer::Top, CopperLayer::Bottom);
        }
        let ends = ring_layers(&self.layers);
        match (ends.iter().min(), ends.iter().max()) {
            (Some(&top), Some(&bottom)) => RingSpan::Between(top, bottom),
            _ => RingSpan::Empty,
        }
    }

    /// The removed rings inside the via's span: the ones that take effect.
    pub fn effective_rings(&self) -> Vec<CopperLayer> {
        effective(&self.removed_rings, self.ring_span())
    }

    /// Whether the ring on `layer` was removed.
    pub fn ring_removed_on(&self, layer: CopperLayer) -> bool {
        self.effective_rings().contains(&layer)
    }
}

/// The layers of `rings` inside `span`; a stale token is left out.
fn effective(rings: &[String], span: RingSpan) -> Vec<CopperLayer> {
    ring_layers(rings)
        .into_iter()
        .filter(|layer| span.contains(*layer))
        .collect()
}

impl Pad {
    /// A plated through-hole pad spans every copper layer; any other pad
    /// has no ring to remove.
    pub fn ring_span(&self) -> RingSpan {
        match self.pad_type {
            PadType::Thru => RingSpan::Between(CopperLayer::Top, CopperLayer::Bottom),
            PadType::Smd | PadType::Connect | PadType::NpThru => RingSpan::Empty,
        }
    }

    /// The removed inner rings of a plated through-hole pad: none on a
    /// surface or unplated pad, and an outer token is stale (a pad keeps
    /// its outer rings).
    pub fn effective_rings(&self) -> Vec<CopperLayer> {
        let mut layers = effective(&self.removed_rings, self.ring_span());
        layers.retain(|layer| matches!(layer, CopperLayer::Inner(_)));
        layers
    }

    /// Whether the ring on `layer` was removed.
    pub fn ring_removed_on(&self, layer: CopperLayer) -> bool {
        self.effective_rings().contains(&layer)
    }
}

/// Whether a via, footprint pad or free pad of `board` has a ring removed:
/// the `snxpcb/1.21` content.
pub fn board_has_removed_rings(board: &PcbBoard) -> bool {
    board.vias.iter().any(|v| !v.removed_rings.is_empty())
        || board
            .footprints
            .iter()
            .flat_map(|f| &f.pads)
            .chain(&board.free.pads)
            .any(|p| !p.removed_rings.is_empty())
}
