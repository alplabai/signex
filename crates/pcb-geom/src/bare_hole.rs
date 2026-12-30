//! Unplated holes that list no copper layer (#4416): no copper of their
//! own, but a hole through every layer. Route gloss and the pour fill ask
//! here, so both agree on which pads are bare holes.

use signex_types::pcb::{Pad, PadType};

use crate::copper::layer_mask;

/// Whether `pad` is an unplated hole that lists no copper layer.
pub(crate) fn is_bare_hole(pad: &Pad) -> bool {
    pad.pad_type == PadType::NpThru && layer_mask(pad.layers.iter().map(String::as_str)) == 0
}
