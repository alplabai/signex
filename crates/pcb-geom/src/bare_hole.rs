//! Unplated holes (#4416). Every pour clears the drill of an unplated pad
//! on every layer and for every net, whatever copper the pad lists
//! ([`is_unplated`]); route gloss reads one that lists no copper layer as a
//! bare hole ([`is_bare_hole`]), whose pad shape blocks as well.

use signex_types::pcb::{Pad, PadType};

use crate::copper::layer_mask;

/// Whether `pad` is an unplated hole.
pub(crate) fn is_unplated(pad: &Pad) -> bool {
    pad.pad_type == PadType::NpThru
}

/// Whether `pad` is an unplated hole that lists no copper layer.
pub(crate) fn is_bare_hole(pad: &Pad) -> bool {
    is_unplated(pad) && layer_mask(pad.layers.iter().map(String::as_str)) == 0
}
