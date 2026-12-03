//! The copper layers a pocket cuts into (#3206): a depth-limited cutout
//! (#2595) is cut from its face (`PocketSide`) to
//! `PcbCutout::pocket_cut_depth`, and reaches a copper layer when its floor
//! lies below that layer's top as seen from the face. Layer depths come from
//! the board's stored stack, or the stack it shows when none is stored
//! (`LayerStack::derived`). Zone fill reads it: `docs/PCB_TOOLS.md`,
//! "Polygon Pour".

use std::borrow::Cow;

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_sketch::PcbCutout;
use signex_types::pcb_stack::{LayerStack, StackLayerKind};
use signex_types::sketch::attr::PocketSide;
use uuid::Uuid;

use crate::copper::layer_bit;

/// What copper a cutout takes away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PocketCopper {
    /// A pocket the stack resolves: `reached` is the [`layer_bit`] mask of
    /// the copper layers its depth cuts into, `known` the mask of every
    /// copper layer the stack places. A layer the stack does not place
    /// cannot be told apart, so it counts as reached.
    Layers { reached: u32, known: u32 },
    /// A pocket whose depth cannot be placed in the stack (a copper or
    /// dielectric row with no thickness, or a copper row naming no copper
    /// layer): it takes the copper of every layer.
    Unresolved,
}

impl PocketCopper {
    /// Whether the pocket takes the copper of any layer of the
    /// [`layer_bit`] mask `layers`.
    pub fn reaches(self, layers: u32) -> bool {
        match self {
            PocketCopper::Layers { reached, known } => layers & (reached | !known) != 0,
            PocketCopper::Unresolved => layers != 0,
        }
    }
}

/// The copper `cutout` takes on `board`; `None` for a through cutout (the
/// board outline's business) and for a pocket no output cuts (no depth, or
/// one not inside the board, `PcbCutout::pocket_cut_depth`).
pub fn pocket_copper(board: &PcbBoard, cutout: &PcbCutout) -> Option<PocketCopper> {
    if cutout.through {
        return None;
    }
    let depth = cutout
        .pocket_cut_depth(board.effective_thickness_mm())
        .ok()?;
    let stack = shown_stack(board);
    Some(match copper_spans(&stack) {
        Some(spans) => reached_from(&spans, cutout.side, depth),
        None => PocketCopper::Unresolved,
    })
}

/// The pockets of `board` whose depth the stack cannot place, in board
/// order: they take the copper of every layer.
pub fn unresolved_pockets(board: &PcbBoard) -> Vec<Uuid> {
    board
        .cutouts()
        .iter()
        .filter(|c| pocket_copper(board, c) == Some(PocketCopper::Unresolved))
        .map(|c| c.uuid)
        .collect()
}

/// The board's stored stack, or the stack it shows when none is stored.
/// Pockets and via barrels (`via_barrel`) both measure in it.
pub(crate) fn shown_stack(board: &PcbBoard) -> Cow<'_, LayerStack> {
    match board.stackup.as_ref().filter(|s| !s.layers.is_empty()) {
        Some(stored) => Cow::Borrowed(stored),
        None => Cow::Owned(LayerStack::derived(&board.layers, board.thickness)),
    }
}

/// One copper row: its [`layer_bit`], and the depth of its top and bottom
/// below the top face, mm.
pub(crate) struct CopperSpan {
    pub(crate) bit: u32,
    pub(crate) top: f64,
    pub(crate) bottom: f64,
}

/// Every copper row of `stack` with its depth, and the stack's total
/// thickness; `None` when a copper or dielectric row has no usable
/// thickness, a mask row a negative or unreadable one, a copper row names
/// no copper layer, or there is no copper row. Overlay and paste rows take
/// no room.
pub(crate) fn copper_spans(stack: &LayerStack) -> Option<(Vec<CopperSpan>, f64)> {
    let mut spans = Vec::new();
    let mut at = 0.0;
    for row in &stack.layers {
        let thickness = row.thickness_mm;
        match row.kind {
            StackLayerKind::Overlay | StackLayerKind::Paste => continue,
            StackLayerKind::SolderMask => {
                if !(thickness.is_finite() && thickness >= 0.0) {
                    return None;
                }
            }
            StackLayerKind::Dielectric => {
                if !(thickness.is_finite() && thickness > 0.0) {
                    return None;
                }
            }
            StackLayerKind::Signal | StackLayerKind::Plane => {
                if !(thickness.is_finite() && thickness > 0.0) {
                    return None;
                }
                let layer = parse_pcb_layer(&row.layer)?.copper()?;
                spans.push(CopperSpan {
                    bit: layer_bit(layer),
                    top: at,
                    bottom: at + thickness,
                });
            }
        }
        at += thickness;
    }
    (!spans.is_empty()).then_some((spans, at))
}

/// The layers a pocket `depth` mm deep from `side` cuts into: those whose
/// face-side surface lies above its floor.
fn reached_from(spans: &(Vec<CopperSpan>, f64), side: PocketSide, depth: f64) -> PocketCopper {
    let (spans, total) = spans;
    let mut reached = 0;
    let mut known = 0;
    for span in spans {
        let from_face = match side {
            PocketSide::Top => span.top,
            PocketSide::Bottom => total - span.bottom,
        };
        known |= 1 << span.bit;
        if depth > from_face {
            reached |= 1 << span.bit;
        }
    }
    PocketCopper::Layers { reached, known }
}

#[cfg(test)]
#[path = "pocket_copper_tests.rs"]
mod tests;
