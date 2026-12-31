//! The board-edge clearance each pour of an open board keeps (#4299), worked
//! out in the core from the rules a check of that board applies, so the
//! canvas, the check and every board query read the same gaps whichever
//! driver asks (ADR-0006). What the gaps are worked out from is named by
//! [`GapInputs`], so a holder of fills can tell when a rule edit left them
//! behind (#4389).

use std::path::Path;

use pcb_geom::EdgeGaps;
use signex_drc::DrcRules;
use signex_drc_dsl::hermetic::compile_rules;
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;

use super::{DocumentState, DrcSetup, GapInputs};

impl DrcSetup {
    /// [`DocumentState::board_pour_edge_gaps`] of a board of this setup: for
    /// an answer read once an edit has run.
    pub(crate) fn pour_edge_gaps(&self, board: &PcbBoard) -> EdgeGaps {
        compile_rules(board, &self.net_classes, &self.layers)
            .map(|rules| rules.pour_edge_gaps(board))
            .unwrap_or_default()
    }

    /// The rules a check of `board` of this setup applies, for an answer
    /// read once an edit has run (#4454); `None` when they do not compile.
    pub(crate) fn rules(&self, board: &PcbBoard) -> Option<DrcRules> {
        compile_rules(board, &self.net_classes, &self.layers).ok()
    }
}

impl DocumentState {
    /// The rules a check of `board` (the open board at `path`) applies, and
    /// its project's net classes: what Interactive Routing keeps (#2389).
    pub(crate) fn board_design_rules(
        &self,
        path: &Path,
        board: &PcbBoard,
    ) -> Result<(DrcRules, Vec<NetClass>), String> {
        let setup = self.drc_setup(self.board_project(path, None));
        let rules = compile_rules(board, &setup.net_classes, &setup.layers)?;
        Ok((rules, setup.net_classes))
    }

    /// The board-edge clearance each pour of `board` (the open board at
    /// `path`) keeps when it fills: the gaps of the rules a check applies.
    /// None when the rules cannot be compiled; a check refuses to run then.
    pub(crate) fn board_pour_edge_gaps(&self, path: &Path, board: &PcbBoard) -> EdgeGaps {
        self.drc_setup(self.board_project(path, None))
            .pour_edge_gaps(board)
    }

    /// Whether `held` are what the gaps of the board at `path`, at
    /// `revision`, are worked out from now; compared in place.
    pub(crate) fn gap_inputs_are(&self, path: &Path, revision: u64, held: &GapInputs) -> bool {
        let project = self.board_project(path, None);
        let stored = project.and_then(|p| p.data.rules.as_ref()).map(|r| &r.drc);
        let classes = project.map_or(&[][..], |p| p.data.net_classes.as_slice());
        held.are(revision, stored, &self.machine_rules.drc, classes)
    }

    /// What the gaps of the board at `path`, at `revision`, are worked out
    /// from now.
    pub(crate) fn gap_inputs(&self, path: &Path, revision: u64) -> GapInputs {
        let project = self.board_project(path, None);
        GapInputs {
            revision,
            project: project
                .and_then(|p| p.data.rules.as_ref())
                .map(|r| r.drc.clone()),
            machine: self.machine_rules.drc.clone(),
            net_classes: project
                .map(|p| p.data.net_classes.clone())
                .unwrap_or_default(),
        }
    }
}
