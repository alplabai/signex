//! The board-edge gap each pour of the compared board keeps (#4299). The
//! board side of a compare is the copper the export writes, and the export
//! fills each pour keeping the gap its project's rules set. What the rules
//! are compiled from is read on the UI side for each candidate board; they
//! are compiled on the worker once the board is read, as a check compiles
//! them (`Signex::board_design_rules`).

use std::fmt;
use std::path::{Path, PathBuf};

use pcb_geom::EdgeGaps;
use signex_drc_dsl::hermetic::{Layers, compile_rules};
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;

use crate::app::state::DocumentState;

/// What compiling the rules of one candidate board reads.
struct BoardSetup {
    path: PathBuf,
    net_classes: Vec<NetClass>,
    layers: Layers,
}

/// The rule setup of each candidate board of a compare; none: no pour
/// keeps a gap.
#[derive(Default)]
pub struct EdgeRules {
    boards: Vec<BoardSetup>,
}

impl fmt::Debug for EdgeRules {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.boards.iter().map(|board| &board.path))
            .finish()
    }
}

impl EdgeRules {
    /// The setup of each of `candidates`, from the project that holds it
    /// (a loose board: this machine's rules), as a check reads it.
    pub(super) fn of(state: &DocumentState, candidates: &[PathBuf]) -> Self {
        let boards = (candidates.iter())
            .map(|path| {
                let setup = state.drc_setup(state.board_project(path, None));
                BoardSetup {
                    path: path.clone(),
                    net_classes: setup.net_classes,
                    layers: setup.layers,
                }
            })
            .collect();
        Self { boards }
    }

    /// The gaps of `board`, read from `path`. None for a board with no
    /// setup here, or whose rules do not compile: a check refuses to run
    /// on that board, and Fabrication Outputs says it wrote no gap.
    pub(super) fn gaps(&self, path: &Path, board: &PcbBoard) -> EdgeGaps {
        (self.boards.iter())
            .find(|setup| setup.path == path)
            .and_then(|setup| compile_rules(board, &setup.net_classes, &setup.layers).ok())
            .map(|rules| rules.pour_edge_gaps(board))
            .unwrap_or_default()
    }
}
