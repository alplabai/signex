//! Board strings on a solder mask layer (#4408): the mask checks read the
//! openings of pads and vias, not strings, so a string there (from a
//! converted board; Signex places none) is named as not checked and the run
//! is not complete.

use signex_i18n_ids::Translatable;
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use uuid::Uuid;

/// A string on a solder mask layer, which the run did not check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaskString {
    pub text: Uuid,
    /// The layer as the board names it.
    pub layer: String,
    /// Whether its TrueType glyphs were not worked out either: it is then
    /// counted once, among the pending strings.
    pub pending: bool,
}

/// The strings of `board` that print something on a solder mask layer, in
/// board order. A blank string draws nothing and is left out.
pub(crate) fn unchecked(board: &PcbBoard) -> Vec<MaskString> {
    (board.texts.iter())
        .filter(|text| !text.text.trim().is_empty())
        .filter(|text| parse_pcb_layer(&text.layer).is_some_and(is_mask))
        .map(|text| MaskString {
            text: text.uuid,
            layer: text.layer.clone(),
            pending: text.glyphs_pending(),
        })
        .collect()
}

fn is_mask(layer: PcbLayer) -> bool {
    matches!(
        layer,
        PcbLayer::Technical(TechnicalLayer::SolderMaskTop | TechnicalLayer::SolderMaskBottom)
    )
}

/// The note on `string`, for the run's notes and Run DRC's Messages.
pub fn mask_string_warning(string: &MaskString) -> Translatable {
    crate::notes::mask_string_not_checked(&string.text.to_string(), &string.layer)
}
