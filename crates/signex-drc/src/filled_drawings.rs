//! Board drawings drawn filled (#4324) on a layer whose check is on but
//! reads no drawing's area: the silkscreen checks measure a drawing's
//! strokes, the mask sliver check reads no board drawing. The Gerber
//! writes the area, so the run names each such layer and is not complete.
//! A footprint's filled drawings are #4326.

use signex_i18n_ids::Translatable;
use signex_types::format::{parse_pcb_layer, pcb_layer_token};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

use crate::DrcRules;
use crate::notes;
use crate::user_rules::LimitKind;

/// The filled board drawings on one layer whose area was not checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UncheckedFills {
    pub layer: PcbLayer,
    /// How many filled drawings the layer holds, at least 1.
    pub count: usize,
}

/// The layers a check reads, each with whether its limit is on for `rules`.
fn checked_layers(rules: &DrcRules) -> [(TechnicalLayer, bool); 4] {
    let silk = rules.board_limit(LimitKind::MinSilkToPad).is_some()
        || rules.board_limit(LimitKind::MinSilkToSilk).is_some();
    let mask = rules.board_limit(LimitKind::MinMaskSliver).is_some();
    [
        (TechnicalLayer::SilkscreenTop, silk),
        (TechnicalLayer::SilkscreenBottom, silk),
        (TechnicalLayer::SolderMaskTop, mask),
        (TechnicalLayer::SolderMaskBottom, mask),
    ]
}

/// Each layer of `board` with a filled board drawing whose check is on for
/// `rules`, top silkscreen, bottom silkscreen, top mask, bottom mask.
pub(crate) fn unchecked_fills(board: &PcbBoard, rules: &DrcRules) -> Vec<UncheckedFills> {
    let mut out = Vec::new();
    for (technical, on) in checked_layers(rules) {
        if !on {
            continue;
        }
        let layer = PcbLayer::Technical(technical);
        let count = (board.graphics.iter())
            .filter(|g| g.drawn_filled() && parse_pcb_layer(&g.layer) == Some(layer))
            .count();
        if count > 0 {
            out.push(UncheckedFills { layer, count });
        }
    }
    out
}

/// The note that names `fills` (`drc-note-filled-drawing-not-checked`);
/// shared with Run DRC's Messages and `check_drc`.
pub fn unchecked_fills_warning(fills: &UncheckedFills) -> Translatable {
    notes::filled_drawing_not_checked(fills.count, &pcb_layer_token(fills.layer))
}
