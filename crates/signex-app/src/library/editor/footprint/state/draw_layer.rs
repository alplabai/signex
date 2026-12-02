//! The layer the footprint editor's drawing tools draw on (#3205).
//!
//! Silkscreen and assembly (fab) graphics keep their four lists; every other
//! non-copper layer is `layer_graphics`. Copper is pads, so nothing is
//! drawn there. The DECISIONS row of 2026-12-01 has the ruling.

use signex_library::primitive::footprint::{Footprint, FpGraphic, FpLayerGraphic};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

/// The draw layer of a new editor: the top silkscreen, where the tools
/// always drew.
pub const DEFAULT_DRAW_LAYER: PcbLayer = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);

/// Where a graphic drawn on a layer is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawList {
    SilkF,
    SilkB,
    FabF,
    FabB,
    /// `Footprint::layer_graphics`, on this layer.
    LayerGraphics(PcbLayer),
}

impl DrawList {
    /// The list `layer` draws into; `None` for a copper layer, which takes
    /// no drawing.
    pub fn of(layer: PcbLayer) -> Option<Self> {
        match layer {
            PcbLayer::Copper(_) => None,
            PcbLayer::Technical(TechnicalLayer::SilkscreenTop) => Some(Self::SilkF),
            PcbLayer::Technical(TechnicalLayer::SilkscreenBottom) => Some(Self::SilkB),
            PcbLayer::Technical(TechnicalLayer::FabTop) => Some(Self::FabF),
            PcbLayer::Technical(TechnicalLayer::FabBottom) => Some(Self::FabB),
            other => Some(Self::LayerGraphics(other)),
        }
    }
}

/// Append `graphic` to the list `layer` draws into. `false`, with the
/// footprint untouched, for a copper layer.
pub fn push_on_layer(fp: &mut Footprint, layer: PcbLayer, graphic: FpGraphic) -> bool {
    let Some(list) = DrawList::of(layer) else {
        return false;
    };
    match list {
        DrawList::SilkF => fp.silk_f.push(graphic),
        DrawList::SilkB => fp.silk_b.push(graphic),
        DrawList::FabF => fp.fab_f.push(graphic),
        DrawList::FabB => fp.fab_b.push(graphic),
        DrawList::LayerGraphics(on) => fp.layer_graphics.push(FpLayerGraphic::new(on, graphic)),
    }
    true
}
