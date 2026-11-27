//! The graphics on other board layers on the editor canvas (#3133): a
//! click takes the one under the cursor, a box the ones it covers. Hidden
//! layers' graphics are never taken; each kind follows its Selection
//! Filter pill, as the silk does.

use iced::widget::canvas;
use signex_library::primitive::footprint::{FpLayerGraphic, layer_graphics_extent_mm};

use crate::library::editor::footprint::state::{EditorMode, FpSelectionMode, PadsTool};
use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};

use super::super::silk_f_hit_at;
use super::super::{FootprintCanvas, FootprintCanvasState};

impl FootprintCanvas<'_> {
    /// Whether the Layers panel shows `g` and the Selection Filter lets a
    /// click or a box take it.
    fn takes_layer_graphic(&self, g: &FpLayerGraphic) -> bool {
        !(self.state.hidden_layer_ids.iter()).any(|h| h == g.layer.as_str())
            && self.state.selection_filter.allows_graphic(&g.graphic)
    }

    /// The topmost takeable graphic under `world`, within `tolerance` mm.
    pub(in crate::library::editor::footprint::canvas) fn layer_graphic_at(
        &self,
        world: (f64, f64),
        tolerance: f64,
    ) -> Option<usize> {
        self.layer_graphics
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, g)| self.takes_layer_graphic(g))
            .find(|(_, g)| {
                silk_f_hit_at(
                    std::slice::from_ref(&g.graphic),
                    world.0,
                    world.1,
                    tolerance,
                )
                .is_some()
            })
            .map(|(idx, _)| idx)
    }

    /// A Select-tool click on a graphic on another layer selects it alone;
    /// pads and silk, drawn above, were tried first.
    pub(in crate::library::editor::footprint::canvas) fn try_layer_graphic_select(
        &self,
        cstate: &FootprintCanvasState,
        world: (f64, f64),
    ) -> Option<canvas::Action<LibraryMessage>> {
        if !matches!(self.state.mode, EditorMode::Normal)
            || self.state.pads_tool != PadsTool::Select
        {
            return None;
        }
        let tolerance = 4.0_f64 / (cstate.scale.max(1.0) as f64);
        let idx = self.layer_graphic_at(world, tolerance)?;
        Some(
            canvas::Action::publish(LibraryMessage::EditorEvent {
                library_path: self.address.library_path.clone(),
                table: self.address.table.clone(),
                row_id: self.address.row_id,
                msg: EditorMsg::Footprint(FootprintEditorMsg::SelectLayerGraphics(vec![idx])),
            })
            .and_capture(),
        )
    }

    /// The takeable graphics a box `(x0, y0, x1, y1)` takes under `mode`,
    /// by each graphic's extent, as the pads go by theirs.
    pub(in crate::library::editor::footprint::canvas) fn layer_graphics_in_box(
        &self,
        mode: FpSelectionMode,
        (x0, y0, x1, y1): (f64, f64, f64, f64),
    ) -> Vec<usize> {
        let mut hits = Vec::new();
        for (idx, g) in self.layer_graphics.iter().enumerate() {
            if !self.takes_layer_graphic(g) {
                continue;
            }
            let Some((gx0, gy0, gx1, gy1)) = layer_graphics_extent_mm(std::slice::from_ref(g))
            else {
                continue;
            };
            let fully_inside = gx0 >= x0 && gx1 <= x1 && gy0 >= y0 && gy1 <= y1;
            let fully_outside = gx1 < x0 || gx0 > x1 || gy1 < y0 || gy0 > y1;
            let keep = match mode {
                FpSelectionMode::Inside => fully_inside,
                FpSelectionMode::Touching => !fully_outside,
                FpSelectionMode::Outside => fully_outside,
            };
            if keep {
                hits.push(idx);
            }
        }
        hits
    }
}
