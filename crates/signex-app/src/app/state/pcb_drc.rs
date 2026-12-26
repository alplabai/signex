//! A board DRC run as Run DRC and `check_drc` share it (ADR-0006 slice 6,
//! #2449): what it reads, how it begins and how it lands. The run state
//! lives in the core (`DocumentState::pcb_drc`, `app/core/checks/drc.rs`).
//! Reads go through the field; a handler writes through these.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

use signex_drc::DrcReport;
use signex_drc_dsl::hermetic::{Layers, drc_layers};
use signex_types::net_class::NetClass;

use super::{DocumentState, LoadedProject};
use crate::app::core::checks::drc::DrcInput;

/// What a DRC run reads besides the board (#2332): the net classes and rule
/// layers of the board's own project. A loose board, in no open project,
/// gets this machine's layer and no net classes.
pub(crate) struct DrcSetup {
    pub(crate) net_classes: Vec<NetClass>,
    pub(crate) layers: Layers,
    pub(crate) is_loose: bool,
}

fn project_net_classes(project: Option<&LoadedProject>) -> Vec<NetClass> {
    project
        .map(|p| p.data.net_classes.clone())
        .unwrap_or_default()
}

impl DocumentState {
    /// What a run of a board of `project` (`None`: a loose board) reads.
    pub(crate) fn drc_setup(&self, project: Option<&LoadedProject>) -> DrcSetup {
        let stored = project.and_then(|p| p.data.rules.as_ref());
        let (profile, project_layer) = drc_layers(stored, &self.machine_rules.drc);
        DrcSetup {
            net_classes: project_net_classes(project),
            layers: Layers {
                profile: profile.cloned(),
                project: project_layer.cloned(),
            },
            is_loose: project.is_none(),
        }
    }

    /// What a run of the board at `board`, of `project`, starts on now.
    pub(crate) fn drc_input(&self, board: &Path, project: Option<&LoadedProject>) -> DrcInput {
        DrcInput {
            path: board.to_path_buf(),
            revision: self.pcb_revisions.get(board).copied().unwrap_or(0),
            net_classes: project_net_classes(project),
        }
    }

    /// Run `generation` landed at `landed_at` with what it `found`; `None`
    /// when it could not produce a report, which keeps the last one. False
    /// when a newer run was begun since, in which case nothing changes.
    pub(crate) fn land_pcb_drc(
        &mut self,
        generation: u64,
        found: Option<(DrcReport, BTreeMap<u32, String>)>,
        landed_at: SystemTime,
    ) -> bool {
        match found {
            Some((report, net_names)) => self
                .pcb_drc
                .finish(generation, report, net_names, landed_at),
            None => self.pcb_drc.abandon(generation),
        }
    }

    /// [`PcbDrc::begin`](crate::app::core::checks::drc::PcbDrc::begin).
    pub(crate) fn begin_pcb_drc(&mut self, input: DrcInput) -> u64 {
        self.pcb_drc.begin(input)
    }

    /// [`PcbDrc::begin_check`](crate::app::core::checks::drc::PcbDrc::begin_check).
    pub(crate) fn begin_pcb_drc_check(&mut self, input: DrcInput) -> u64 {
        self.pcb_drc.begin_check(input)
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
