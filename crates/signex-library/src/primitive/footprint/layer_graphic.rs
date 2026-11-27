//! A footprint graphic on a board layer of its own (#3133): mechanical,
//! assembly, documentation and the other non-copper layers the four
//! silkscreen and fabrication lists do not cover. The layer is the board's
//! own layer id, so placement copies the graphic to the same layer.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb_layer::PcbLayer;

use super::*;

/// One graphic and the board layer it is drawn on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FpLayerGraphic {
    /// The board layer id (`Mechanical3`, `TopAssembly`, `Notes`, ...), as
    /// the board file spells it. A name this build does not know is kept
    /// as written; placement refuses it.
    pub layer: LayerId,
    pub graphic: FpGraphic,
}

impl FpLayerGraphic {
    pub fn new(layer: PcbLayer, graphic: FpGraphic) -> Self {
        Self {
            layer: LayerId::new(signex_types::format::pcb_layer_token(layer)),
            graphic,
        }
    }

    /// The board layer the id names; `None` for a name this build does not
    /// know.
    pub fn board_layer(&self) -> Option<PcbLayer> {
        parse_pcb_layer(self.layer.as_str())
    }
}
