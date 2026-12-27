//! Changing a board's mechanical layer pairs (#4331): the new options and
//! every bottom-side footprint moved to the new pairs, run together as one
//! undo step, so the board ends as if each bottom part had been flipped
//! under the new pairs (as `ReplaceFootprint` would re-flip it).

use signex_types::pcb::PcbBoard;
use signex_types::pcb_mechanical_pairs::MechanicalPairs;

use super::BoardCommand;

/// The commands that give `board` the mechanical layer `pairs`: the board
/// options, then each bottom-side footprint whose paired layers move
/// (`pcb_geom::rebind_bottom_footprint`). Empty when the pairs are the
/// board's already.
pub fn set_mechanical_pairs(board: &PcbBoard, pairs: MechanicalPairs) -> Vec<BoardCommand> {
    let old = &board.options.mechanical_pairs;
    if *old == pairs {
        return Vec::new();
    }
    let moved = board.footprints.iter().filter_map(|footprint| {
        let mut rebound = footprint.clone();
        pcb_geom::rebind_bottom_footprint(&mut rebound, old, &pairs).then(|| {
            BoardCommand::RestoreFootprint {
                footprint: Box::new(rebound),
            }
        })
    });
    let moved: Vec<BoardCommand> = moved.collect();
    let mut options = board.options.clone();
    options.mechanical_pairs = pairs;
    let mut commands = vec![BoardCommand::SetBoardOptions {
        options: Box::new(options),
    }];
    commands.extend(moved);
    commands
}
