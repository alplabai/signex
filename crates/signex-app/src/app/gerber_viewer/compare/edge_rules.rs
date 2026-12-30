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

    /// One board's setup, `net_classes` and no rule layers, for a test.
    #[cfg(test)]
    pub(super) fn of_setup(path: &Path, net_classes: Vec<NetClass>) -> Self {
        Self {
            boards: vec![BoardSetup {
                path: path.to_path_buf(),
                net_classes,
                layers: Layers {
                    profile: None,
                    project: None,
                },
            }],
        }
    }

    /// The gaps of `board`, read from `path`, and the Messages line when
    /// they are short of the rule text: none when its rules do not compile
    /// (#4382; a check refuses to run on that board), only those of the
    /// rules that apply when some are not applied (#4389). The compare says
    /// it as Fabrication Outputs does. A board with no setup here keeps no
    /// gap and says nothing.
    pub(super) fn gaps(&self, path: &Path, board: &PcbBoard) -> (EdgeGaps, Option<String>) {
        let Some(setup) = self.boards.iter().find(|setup| setup.path == path) else {
            return (EdgeGaps::none(), None);
        };
        let compiled = compile_rules(board, &setup.net_classes, &setup.layers);
        signex_output::fab::pour_edge_gaps(
            board,
            compiled.as_ref().map_err(String::as_str),
            signex_output::fab::GaplessPours::Compared,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::pcb::PcbSetup;

    fn rules_for(path: &Path) -> EdgeRules {
        EdgeRules {
            boards: vec![BoardSetup {
                path: path.to_path_buf(),
                net_classes: Vec::new(),
                layers: Layers {
                    profile: None,
                    project: None,
                },
            }],
        }
    }

    /// #4382: rules that do not compile give no gap and say why, for the
    /// compare's Messages line; a board with no setup says nothing.
    #[test]
    fn rules_that_do_not_compile_say_why() {
        let path = Path::new("/p/board.snxpcb");
        let mut board = super::super::fixtures_tests::written_board();
        let mut setup: PcbSetup = serde_json::from_value(serde_json::json!({})).expect("a setup");
        // A clearance that is no number: the board's rules do not compile.
        setup.clearance = f64::NAN;
        board.setup = Some(setup);
        let (gaps, why) = rules_for(path).gaps(path, &board);
        assert!(gaps.is_empty());
        assert!(
            why.is_some_and(|w| w.contains("clearance")),
            "the reason is kept"
        );
        let (gaps, why) = EdgeRules::default().gaps(path, &board);
        assert!(gaps.is_empty() && why.is_none());
    }
}
