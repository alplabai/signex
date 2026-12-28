//! Changing a board's mechanical layer pairs (#4331): the new options as one
//! undo step. The pairs decide where a part's drawings go when it changes
//! side afterwards; parts already on the bottom keep their drawing layers
//! (maintainer, 2026-12-28): one may come from an import with its drawings
//! on the right layer already. Those with a drawing on a newly paired layer
//! are named instead, so the person can flip them by hand.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::pcb_layer::PcbLayer;
use signex_types::pcb_mechanical_pairs::MechanicalPairs;

use super::BoardCommand;

/// The commands that give `board` the mechanical layer `pairs`: the board
/// options alone, no footprint moved. Empty when the pairs are the board's
/// already.
pub fn set_mechanical_pairs(board: &PcbBoard, pairs: MechanicalPairs) -> Vec<BoardCommand> {
    if board.options.mechanical_pairs == pairs {
        return Vec::new();
    }
    let mut options = board.options.clone();
    options.mechanical_pairs = pairs;
    vec![BoardCommand::SetBoardOptions {
        options: Box::new(options),
    }]
}

/// The bottom-side parts of `board`, in board order, with a drawing (a
/// graphic or a property text) on a layer `pairs` gives another partner
/// than the board's pairs do now: setting `pairs` leaves them as they are.
pub fn bottom_parts_on_new_pairs<'a>(
    board: &'a PcbBoard,
    pairs: &MechanicalPairs,
) -> Vec<&'a Footprint> {
    let old = &board.options.mechanical_pairs;
    let newly_paired = |layer: &str| match parse_pcb_layer(layer) {
        Some(PcbLayer::Mechanical(mech)) => {
            let partner = pairs.partner(mech);
            partner.is_some() && partner != old.partner(mech)
        }
        _ => false,
    };
    let on_bottom = |fp: &&Footprint| pcb_geom::Side::of_layer(&fp.layer) == pcb_geom::Side::Bottom;
    let drawn_on_new_pair = |fp: &&Footprint| {
        let graphics = fp.graphics.iter().map(|g| g.layer.as_str());
        let texts = fp.properties.iter().filter_map(|p| p.layer.as_deref());
        graphics.chain(texts).any(newly_paired)
    };
    (board.footprints.iter())
        .filter(on_bottom)
        .filter(drawn_on_new_pair)
        .collect()
}
