//! A board's copper layers numbered by stack position (#2569): top copper
//! is L1, the inner layers L2 .. Ln-1 in stack order, bottom copper Ln.
//! Every surface that names a board's copper layer reads its number here,
//! so the names follow a stack edit at once. See `docs/PCB_LAYER_STACK.md`,
//! "Copper layer names".

use crate::pcb::{LayerDef, PcbBoard};
use crate::pcb_layer::CopperLayer;
use crate::pcb_stack::board_copper_layers;

/// The copper layers of a board, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopperOrder {
    layers: Vec<CopperLayer>,
}

impl Default for CopperOrder {
    /// Two copper layers, the order of a board that lists none.
    fn default() -> Self {
        Self {
            layers: vec![CopperLayer::Top, CopperLayer::Bottom],
        }
    }
}

impl CopperOrder {
    /// The order of the copper layers a board's layer list names; Top and
    /// Bottom when it names none.
    pub fn of_layers(layers: &[LayerDef]) -> Self {
        Self {
            layers: board_copper_layers(layers),
        }
    }

    /// The order of `layers`, sorted top to bottom and without repeats.
    pub fn from_layers(layers: impl IntoIterator<Item = CopperLayer>) -> Self {
        let mut layers: Vec<CopperLayer> = layers.into_iter().collect();
        layers.sort();
        layers.dedup();
        if layers.is_empty() {
            return Self::default();
        }
        Self { layers }
    }

    /// The copper layers, top to bottom.
    pub fn layers(&self) -> &[CopperLayer] {
        &self.layers
    }

    /// How many copper layers the board has.
    pub fn count(&self) -> usize {
        self.layers.len()
    }

    /// The stack number of `layer`, 1 for the top. A layer the board does
    /// not list (an item left on a removed layer) takes the place it would
    /// have among the listed ones, so it still reads as a copper layer.
    pub fn number(&self, layer: CopperLayer) -> u32 {
        let place = match self.layers.binary_search(&layer) {
            Ok(i) | Err(i) => i,
        };
        u32::try_from(place + 1).unwrap_or(u32::MAX)
    }

    /// The stack name of `layer`, `L` and its [`number`](Self::number):
    /// `L1` the top. The name the output files carry, in every language
    /// (#3331).
    pub fn name(&self, layer: CopperLayer) -> String {
        format!("L{}", self.number(layer))
    }
}

impl PcbBoard {
    /// The board's copper layers numbered by stack position (#2569).
    pub fn copper_order(&self) -> CopperOrder {
        CopperOrder::of_layers(&self.layers)
    }
}

#[cfg(test)]
#[path = "pcb_copper_order_tests.rs"]
mod tests;
