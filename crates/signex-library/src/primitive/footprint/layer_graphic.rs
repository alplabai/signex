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

/// The box `(min_x, min_y, max_x, max_y)` in mm around `graphics`, for a
/// view that fits them (#3133): line and rectangle ends, circle and arc
/// squares, polygon vertices and text anchors. `None` when empty.
pub fn layer_graphics_extent_mm(graphics: &[FpLayerGraphic]) -> Option<(f64, f64, f64, f64)> {
    let mut points: Vec<[f64; 2]> = Vec::new();
    for g in graphics {
        match &g.graphic.kind {
            FpGraphicKind::Line { from, to } | FpGraphicKind::Rectangle { from, to } => {
                points.extend([*from, *to]);
            }
            FpGraphicKind::Circle { center, radius }
            | FpGraphicKind::Arc { center, radius, .. } => {
                points.push([center[0] - radius, center[1] - radius]);
                points.push([center[0] + radius, center[1] + radius]);
            }
            FpGraphicKind::Polygon { vertices } => points.extend(vertices.iter().copied()),
            FpGraphicKind::Text { position, .. } => points.push(*position),
        }
    }
    points.into_iter().fold(None, |bbox, [x, y]| {
        Some(match bbox {
            Some((a, b, c, d)) => (
                f64::min(a, x),
                f64::min(b, y),
                f64::max(c, x),
                f64::max(d, y),
            ),
            None => (x, y, x, y),
        })
    })
}
