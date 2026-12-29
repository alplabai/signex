//! Every pad's grown mask and paste openings, swept once per run (#4335):
//! the mask checks (slivers, silkscreen-to-mask), the list of openings the
//! checks could not measure and the openings the fabrication outputs refuse
//! all read this one value, so each pad's openings are offset and measured
//! once, and the three agree.

use pcb_geom::{GeomError, ItemRef, Shape, pad_shape};
use signex_types::pcb::{Footprint, Pad, PcbBoard};
use signex_types::pcb_free::free_pad_frame;
use signex_types::pcb_pad_mask::MaskKind;

use crate::unbuildable_openings::{GrownOpening, grown_openings};

/// Each pad's openings, the footprints' pads in board order, then the free
/// pads.
pub(crate) struct GrownOpenings<'b> {
    pub(crate) pads: Vec<GrownPad<'b>>,
}

/// One pad and its openings.
pub(crate) struct GrownPad<'b> {
    pub(crate) owner: ItemRef,
    pub(crate) pad: &'b Pad,
    pub(crate) net: u32,
    /// Its footprint; `None` for a free pad.
    pub(crate) footprint: Option<&'b Footprint>,
    pub(crate) openings: Vec<GrownPiece>,
}

/// One opening, with its shape at its size on its face when it is a solder
/// mask opening (the mask checks measure those), or why it has none.
pub(crate) struct GrownPiece {
    pub(crate) grown: GrownOpening,
    pub(crate) shape: Option<Result<Shape, GeomError>>,
}

impl<'b> GrownOpenings<'b> {
    pub(crate) fn of(board: &'b PcbBoard) -> Self {
        let frame = free_pad_frame();
        let placed = (board.footprints.iter()).flat_map(|footprint| {
            (footprint.pads.iter()).map(move |pad| {
                let owner = ItemRef::Pad {
                    footprint: footprint.uuid,
                    pad: pad.uuid,
                };
                (footprint, pad, owner, Some(footprint))
            })
        });
        let free =
            (board.free.pads.iter()).map(|pad| (&frame, pad, ItemRef::FreePad(pad.uuid), None));
        let pads = (placed.chain(free))
            .map(|(footprint, pad, owner, placed_on)| {
                let openings = (grown_openings(board, footprint, pad).into_iter())
                    .map(|grown| {
                        let shape = (grown.kind == MaskKind::Solder)
                            .then(|| pad_shape(footprint, &grown.opening.sized_on(grown.copper)));
                        GrownPiece { grown, shape }
                    })
                    .collect();
                GrownPad {
                    owner,
                    pad,
                    net: pad.net_number(),
                    footprint: placed_on,
                    openings,
                }
            })
            .collect();
        GrownOpenings { pads }
    }
}

#[cfg(test)]
thread_local! {
    /// How many pads [`grown_openings`] swept on this thread.
    static SWEPT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts one pad's sweep (tests only).
#[cfg(test)]
pub(crate) fn count_sweep() {
    SWEPT.with(|n| n.set(n.get() + 1));
}

/// The pads swept on this thread since the last call, and the count reset.
#[cfg(test)]
pub(crate) fn take_swept() -> usize {
    SWEPT.with(|n| n.replace(0))
}
