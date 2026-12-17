//! The board's stack as a side view reads it (#3497, #3618): each copper
//! layer with the dielectric under it, a drilled span and its depth. The
//! routing page draws a via style on it; the Via and Pad panels a placed
//! via or through-hole pad, whose removed rings (#3499) are bare rows.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Pad, PadType, PcbBoard, Via, ViaType};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_pad_mask::MaskKind;
use signex_types::pcb_stack::{LayerStack, StackLayerKind, copper_at};
use signex_types::pcb_via_protection::ViaProtection;

use crate::panels::pcb_primitive_properties::{SideViewFacts, shared};

/// The stack's copper rows, top first, and a span drilled through them.
pub(crate) struct StackSection {
    /// Each copper layer and the dielectric under it, mm (0 under the last).
    pub copper: Vec<(CopperLayer, f64)>,
    /// The span's first and last row, 0-based.
    pub span: (usize, usize),
    /// The drilled depth, from the span's first copper to its last, mm.
    pub depth_mm: f64,
    /// The whole stack's thickness, mm.
    pub stack_mm: f64,
}

/// The board's stack (its stored stack, else the one derived from its
/// layers) drilled over `span`, 1-based as `pcb_geom::via_span` gives it;
/// `None` drills every row.
pub(crate) fn stack_section(board: &PcbBoard, span: Option<(usize, usize)>) -> StackSection {
    let stack = board
        .stackup
        .clone()
        .unwrap_or_else(|| LayerStack::derived(&board.layers, board.thickness));
    let rows: Vec<_> = stack.layers.iter().collect();
    let copper_rows: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind.is_copper())
        .map(|(i, _)| i)
        .collect();
    let count = copper_rows.len();
    let copper = copper_rows
        .iter()
        .enumerate()
        .map(|(n, &row)| {
            let layer = parse_pcb_layer(&rows[row].layer)
                .and_then(PcbLayer::copper)
                .or_else(|| copper_at(n, count))
                .unwrap_or(CopperLayer::Top);
            let below: f64 = copper_rows
                .get(n + 1)
                .map(|&next| {
                    rows[row + 1..next]
                        .iter()
                        .filter(|r| r.kind == StackLayerKind::Dielectric)
                        .map(|r| r.thickness_mm)
                        .sum()
                })
                .unwrap_or(0.0);
            (layer, below)
        })
        .collect();
    let last = count.saturating_sub(1);
    let span = span.map_or((0, last), |(from, to)| {
        (
            from.saturating_sub(1).min(last),
            to.saturating_sub(1).min(last),
        )
    });
    let depth_mm = match (copper_rows.get(span.0), copper_rows.get(span.1)) {
        (Some(&a), Some(&b)) if b >= a => rows[a..=b].iter().map(|r| r.thickness_mm).sum(),
        _ => 0.0,
    };
    StackSection {
        copper,
        span,
        depth_mm,
        stack_mm: stack.total_thickness_mm(),
    }
}

/// The side view of `vias` (#3618): only when they share everything it
/// draws, a kind, a span, removed rings, protection and each face's mask
/// opening (mockup row 96b's multi-selection rule); `None` otherwise, so a
/// mixed selection shows no side view at all. The drawn diameter and drill
/// are checked once the type is known (`ViaFacts::side_sizes`).
pub(super) fn via_side(
    board: &PcbBoard,
    stack: &[CopperLayer],
    vias: &[&Via],
) -> Option<SideViewFacts> {
    let (kind, span, rings, _drawn) = shared(vias.iter().map(|v| {
        let a = &v.attributes;
        (
            v.via_type,
            pcb_geom::via_span(stack, v),
            sorted(v.effective_rings()),
            (
                ViaProtection::of_via(v),
                a.top.expansion,
                a.bottom.expansion,
                a.from_hole_edge,
            ),
        )
    }))?;
    let section = stack_section(board, Some(span?));
    Some(side_facts(section, &rings, kind == ViaType::Micro))
}

/// The side view of `pads` (#3618): plated through-hole pads that share
/// their removed rings and solder mask expansion; `None` for any other pad
/// or a mixed selection. The size and hole are checked with the other
/// facts (`PadFacts::side_sizes`).
pub(super) fn pad_side(board: &PcbBoard, pads: &[&Pad]) -> Option<SideViewFacts> {
    let (rings, _mask) = shared(pads.iter().map(|p| {
        let plated = p.pad_type == PadType::Thru && p.drill.is_some();
        (
            plated.then(|| sorted(p.effective_rings())),
            board.pad_mask_value(p, MaskKind::Solder),
        )
    }))?;
    Some(side_facts(stack_section(board, None), &rings?, false))
}

fn sorted(mut rings: Vec<CopperLayer>) -> Vec<CopperLayer> {
    rings.sort();
    rings.dedup();
    rings
}

/// The bare rows are the removed rings' rows inside the span: a token for
/// a layer the stack lacks or the span leaves out draws none.
fn side_facts(section: StackSection, rings: &[CopperLayer], is_micro: bool) -> SideViewFacts {
    let (from, to) = section.span;
    let bare_rows = (from..=to)
        .filter(|&row| {
            section
                .copper
                .get(row)
                .is_some_and(|(layer, _)| rings.contains(layer))
        })
        .collect();
    SideViewFacts {
        copper: section.copper,
        span: section.span,
        bare_rows,
        depth_mm: section.depth_mm,
        is_micro,
    }
}
