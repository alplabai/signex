//! Unplated holes (#4416). Every pour clears the drill of an unplated pad
//! on every layer and for every net, whatever copper the pad lists
//! ([`is_unplated`]); route gloss reads one that lists no copper layer as a
//! bare hole ([`is_bare_hole`]), whose pad shape blocks as well. A plated
//! pad's drill stands bare too on a layer where the pad has no land
//! ([`landless_layers`], #4518): every pour clears it there and relieves
//! nothing.

use signex_types::pcb::{Footprint, Pad, PadType, Point};

use crate::copper::{copper_layers, layer_bit, layer_mask, pad_layers, pad_removed_layers};
use crate::units::mm_to_nm;

/// Whether `pad` is an unplated hole.
pub(crate) fn is_unplated(pad: &Pad) -> bool {
    pad.pad_type == PadType::NpThru
}

/// Whether `pad` is an unplated hole that lists no copper layer.
pub(crate) fn is_bare_hole(pad: &Pad) -> bool {
    is_unplated(pad) && layer_mask(pad.layers.iter().map(String::as_str)) == 0
}

/// The [`layer_bit`] mask of the copper layers on which the plated
/// through-hole pad `pad` of `footprint` has no land (#4518): those whose
/// ring was removed, and those where its copper has no size (a pad with a
/// custom outline has its outline). 0 for any other pad.
pub(crate) fn landless_layers(footprint: &Footprint, pad: &Pad) -> u32 {
    if pad.pad_type != PadType::Thru {
        return 0;
    }
    let sizeless = copper_layers(pad_layers(footprint, pad))
        .into_iter()
        .filter(|&layer| pad.custom_outline.is_empty() && has_no_size(pad.size_on(layer)))
        .fold(0, |mask, layer| mask | 1 << layer_bit(layer));
    sizeless | pad_removed_layers(footprint, pad)
}

/// Whether a pad `size` draws no copper: a side whose half is 0 nm, as
/// the pad's shape reads it (`pad_shape`).
fn has_no_size(size: Point) -> bool {
    let no_half = |side: f64| mm_to_nm(side, "pad.size").is_ok_and(|nm| nm / 2 == 0);
    no_half(size.x) || no_half(size.y)
}
