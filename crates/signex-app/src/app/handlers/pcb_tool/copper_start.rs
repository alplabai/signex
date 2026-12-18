//! A copper tool started while a non-copper layer is active (#3981): the
//! board view's copper layer becomes active, as Properties shows it, and the
//! status bar says so. Once the tool runs, choosing a non-copper layer is
//! refused as before.

use signex_i18n::{ids, t};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};

use crate::app::Signex;
use crate::app::pcb_tools::BoardPlaceTool;

impl Signex {
    /// For a `tool` that draws on copper, started while the active layer of
    /// the board in view is not copper: make Top active, or the first shown
    /// copper layer when Top is hidden. The status bar's line for it, or
    /// `None` when nothing changed (copper is active already, hidden or not,
    /// or no copper layer is shown).
    pub(super) fn make_copper_active_for(&mut self, tool: BoardPlaceTool) -> Option<String> {
        make_copper_active_for(self, tool)
    }
}

fn make_copper_active_for(app: &mut Signex, tool: BoardPlaceTool) -> Option<String> {
    let path = app.active_tab_path()?;
    let view = app.pcb_layer_view(&path);
    if view.active().copper().is_some() {
        return None;
    }
    let board = app.active_pcb()?;
    let copper = signex_types::pcb_stack::board_copper_layers(&board.layers);
    let order = signex_types::pcb_copper_order::CopperOrder::from_layers(copper.iter().copied());
    let shown = |layer: &CopperLayer| !view.is_hidden(PcbLayer::Copper(*layer));
    let layer = copper
        .iter()
        .copied()
        .filter(shown)
        .find(|layer| *layer == CopperLayer::Top)
        .or_else(|| copper.iter().copied().find(shown))?;
    app.edit_pcb_view_at(&path, |view, _| view.set_active(layer));
    let i18n = &app.ui_state.i18n;
    let name = t!(i18n, tool.name()).into_string();
    let layer = crate::pcb_canvas::layer_style::copper_name(i18n, &order, layer).into_string();
    let line = t!(i18n, ids::PCB_TOOL_COPPER_MADE_ACTIVE, "tool" => name, "layer" => layer);
    let line = line.into_string();
    crate::diagnostics::log_info(&line);
    Some(line)
}
