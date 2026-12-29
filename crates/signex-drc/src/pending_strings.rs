//! TrueType board strings whose glyphs are not worked out when a run reads
//! the board (#4383, `BoardText::glyphs_pending`): the run would measure
//! their stroke text, not what prints, so it says so and is not complete.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

/// How many pending strings of `board` lie on a layer a check reads: copper,
/// silkscreen or solder mask.
pub(crate) fn count(board: &PcbBoard) -> usize {
    (board.texts.iter())
        .filter(|text| text.glyphs_pending())
        .filter(|text| parse_pcb_layer(&text.layer).is_some_and(is_checked))
        .count()
}

fn is_checked(layer: PcbLayer) -> bool {
    layer.copper().is_some()
        || matches!(
            layer,
            PcbLayer::Technical(
                TechnicalLayer::SilkscreenTop
                    | TechnicalLayer::SilkscreenBottom
                    | TechnicalLayer::SolderMaskTop
                    | TechnicalLayer::SolderMaskBottom
            )
        )
}
