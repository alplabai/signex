//! Bounding-box text (item ③). A drag-rect sets the frame; the
//! string is aligned/clipped inside it at render time
//! (`canvas/draw_silk.rs`). No auto-wrap/reflow.

use signex_library::primitive::footprint::{Footprint, FpGraphic, FpGraphicKind};
use signex_types::pcb_layer::PcbLayer;

use super::state::draw_layer::push_on_layer;

/// Append a framed string on `layer` (the draw layer, #3205). `content`
/// starts empty; the user edits it via the existing text-edit flow after
/// placement. `size` / `stroke_width` match the `FootprintAddText` (Place
/// String) defaults so a framed string renders identically to an unframed
/// one at the same font size. `false`, with nothing added, for a copper
/// layer.
pub fn add_text_frame(
    fp: &mut Footprint,
    layer: PcbLayer,
    x_mm: f64,
    y_mm: f64,
    w_mm: f64,
    h_mm: f64,
) -> bool {
    let frame = FpGraphic {
        kind: FpGraphicKind::Text {
            position: [x_mm, y_mm],
            content: String::new(),
            size: 1.0,
            frame: Some((w_mm as f32, h_mm as f32)),
        },
        stroke_width: 0.0,
        filled: false,
        sketch_entity: None,
    };
    push_on_layer(fp, layer, frame)
}
