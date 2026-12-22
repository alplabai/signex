//! The writes to the board DRC run state, which lives in the core
//! (`DocumentState::pcb_drc`, `app/core/checks/drc.rs`; ADR-0006 slice 4b,
//! #2449). Reads go through the field; a handler writes through these.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

use signex_drc::DrcReport;

use super::DocumentState;
use crate::app::core::checks::drc::DrcInput;

impl DocumentState {
    /// [`PcbDrc::begin`](crate::app::core::checks::drc::PcbDrc::begin).
    pub(crate) fn begin_pcb_drc(&mut self, input: DrcInput) -> u64 {
        self.pcb_drc.begin(input)
    }

    /// [`PcbDrc::begin_check`](crate::app::core::checks::drc::PcbDrc::begin_check).
    pub(crate) fn begin_pcb_drc_check(&mut self, input: DrcInput) -> u64 {
        self.pcb_drc.begin_check(input)
    }

    /// [`PcbDrc::finish`](crate::app::core::checks::drc::PcbDrc::finish).
    pub(crate) fn finish_pcb_drc(
        &mut self,
        generation: u64,
        report: DrcReport,
        net_names: BTreeMap<u32, String>,
        finished_at: SystemTime,
    ) -> bool {
        self.pcb_drc
            .finish(generation, report, net_names, finished_at)
    }

    /// [`PcbDrc::abandon`](crate::app::core::checks::drc::PcbDrc::abandon).
    pub(crate) fn abandon_pcb_drc(&mut self, generation: u64) -> bool {
        self.pcb_drc.abandon(generation)
    }

    /// [`PcbDrc::carry_revision`](crate::app::core::checks::drc::PcbDrc::carry_revision).
    pub(crate) fn carry_pcb_drc_revision(&mut self, path: &Path, from: u64, to: u64) {
        self.pcb_drc.carry_revision(path, from, to);
    }
}
