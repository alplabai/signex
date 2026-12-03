//! The board setup (#3479): [`BoardCommand::SetBoardSetup`] replaces it
//! whole, so its inverse is exact; every check runs before the write.

use signex_types::pcb::{PcbBoard, PcbSetup};

use super::command::{Applied, BoardCommand, BoardPatch, BoardPatchKind};
use super::error::BoardCommandError;

pub(super) fn set(
    board: &mut PcbBoard,
    setup: Option<Box<PcbSetup>>,
) -> Result<Applied, BoardCommandError> {
    if let Some(setup) = setup.as_deref() {
        check(setup)?;
    }
    let previous = std::mem::replace(&mut board.setup, setup.map(|s| *s));
    Ok(Applied {
        inverse: BoardCommand::SetBoardSetup {
            setup: previous.map(Box::new),
        },
        patch: BoardPatch {
            kind: BoardPatchKind::SetupChanged,
            items: Vec::new(),
        },
    })
}

fn check(setup: &PcbSetup) -> Result<(), BoardCommandError> {
    let values = [
        (setup.grid_size, "grid_size"),
        (setup.trace_width, "trace_width"),
        (setup.via_diameter, "via_diameter"),
        (setup.via_drill, "via_drill"),
        (setup.clearance, "clearance"),
        (setup.track_min_width, "track_min_width"),
        (setup.via_min_diameter, "via_min_diameter"),
        (setup.via_min_drill, "via_min_drill"),
    ];
    for (value, field) in values {
        if !value.is_finite() {
            return Err(BoardCommandError::NonFinite { field });
        }
    }
    if let Some(mm) = setup.pour_clearance {
        if !mm.is_finite() {
            return Err(BoardCommandError::NonFinite {
                field: "pour_clearance",
            });
        }
        if mm <= 0.0 {
            return Err(BoardCommandError::NotPositive {
                field: "pour_clearance",
            });
        }
    }
    Ok(())
}
