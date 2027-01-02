//! TrueType board texts whose glyphs are not worked out when a run reads
//! the board (#4383, `BoardText::glyphs_pending`,
//! `PcbProperty::glyphs_pending`): the run would measure their stroke text,
//! not what prints, so it says so and is not complete. A board string
//! counts, and so does a footprint's shown designator or comment and its
//! free text (#4582).

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

/// How many pending texts of `board` lie on a layer a check reads: copper,
/// silkscreen or solder mask.
pub(crate) fn count(board: &PcbBoard) -> usize {
    let strings = (board.texts.iter())
        .filter(|text| text.glyphs_pending())
        .filter(|text| parse_pcb_layer(&text.layer).is_some_and(is_checked))
        .count();
    let footprint_texts: usize = (board.footprints.iter())
        .map(|footprint| {
            (pcb_geom::footprint_texts(footprint).into_iter())
                .filter(|text| footprint.properties[text.index].glyphs_pending())
                .filter(|text| is_checked(text.layer))
                .count()
        })
        .sum();
    let free_texts = (board.footprints.iter())
        .flat_map(|footprint| {
            (footprint.graphics.iter()).filter_map(move |graphic| {
                pcb_geom::footprint_free_text(footprint, graphic).ok()?
            })
        })
        .filter(|text| text.glyphs_pending())
        .filter(|text| parse_pcb_layer(&text.layer).is_some_and(is_checked))
        .count();
    strings + footprint_texts + free_texts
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
