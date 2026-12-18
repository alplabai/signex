//! The one Messages line every path that copies a library footprint's
//! graphics onto a board gives (#3133): the mechanical layers those graphics
//! are on that the board's layer table does not list. Place from the
//! Components panel, Update PCB (and Compare Board's Apply, which runs the
//! same change list), and the footprint swap, which the picker and the
//! `change_footprint` edit both run, call [`Signex::report_unlisted_layers`].
//! The graphics are placed on those layers all the same.

use std::path::Path;

use signex_i18n::{ids, t};
use signex_types::pcb::Footprint;
use signex_types::pcb_layer::PcbLayer;

use crate::app::Signex;
use crate::pcb_canvas::layer_style;

impl Signex {
    /// Say which mechanical layers the graphics of `footprint`, put on
    /// `board` for `part` (a part number or designators), are on that the
    /// board does not list. Nothing when it lists them all or is not open.
    pub(crate) fn report_unlisted_layers(&self, board: &Path, part: &str, footprint: &Footprint) {
        report_unlisted_layers(self, board, part, footprint)
    }
}

fn report_unlisted_layers(app: &Signex, board: &Path, part: &str, footprint: &Footprint) {
    let Some(open) = app.document_state.pcb_board(board) else {
        return;
    };
    let missing = signex_library::unlisted_mechanical_layers(footprint, &open.layers);
    if missing.is_empty() {
        return;
    }
    let i18n = &app.ui_state.i18n;
    let order = open.copper_order();
    let layers: Vec<String> = missing
        .into_iter()
        .map(|m| layer_style::layer_name(i18n, &order, PcbLayer::Mechanical(m)).into_string())
        .collect();
    crate::diagnostics::log_warning(
        t!(
            i18n,
            ids::PCB_PLACE_PART_LAYERS_MISSING,
            "part" => part,
            "layers" => layers.join(", ")
        )
        .into_string(),
    );
}
