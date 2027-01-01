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
use signex_types::output_job::{CheckedRules, RulesSource};

use super::{DocumentState, DrcDone, DrcInput, LoadedProject};

/// What a DRC run reads besides the board (#2332): the net classes and rule
/// layers of the board's own project. A loose board, in no open project,
/// gets this machine's layer and no net classes.
pub(crate) struct DrcSetup {
    pub(crate) net_classes: Vec<NetClass>,
    pub(crate) layers: Layers,
    pub(crate) is_loose: bool,
}

/// Who asked for a DRC run of an open board.
#[derive(Debug, Clone, Copy)]
pub(crate) enum DrcAsker {
    RunDrc,
    Check,
}

/// A run under way: the number its result lands with, and what it reads.
pub(crate) struct DrcStart {
    pub(crate) generation: u64,
    pub(crate) setup: DrcSetup,
}

impl DocumentState {
    /// What a run of a board of `project` (`None`: a loose board) reads.
    pub(crate) fn drc_setup(&self, project: Option<&LoadedProject>) -> DrcSetup {
        let stored = project.and_then(|p| p.data.rules.as_ref());
        let (profile, project_layer) = drc_layers(stored, &self.machine_rules.drc);
        DrcSetup {
            net_classes: project
                .map(|p| p.data.net_classes.clone())
                .unwrap_or_default(),
            layers: Layers {
                profile: profile.cloned(),
                project: project_layer.cloned(),
            },
            is_loose: project.is_none(),
        }
    }

    /// The rules a check of a board of `project` (`None`: a loose board)
    /// applies (#4259): the project's stored rules, else this machine's
    /// profile, as [`Self::drc_setup`] picks them.
    pub(crate) fn checked_drc_rules_of(&self, project: Option<&LoadedProject>) -> CheckedRules {
        match project.and_then(|p| p.data.rules.as_ref()) {
            Some(stored) => CheckedRules::of(RulesSource::Project, &stored.drc),
            None => CheckedRules::of(RulesSource::MachineProfile, &self.machine_rules.drc),
        }
    }

    /// Whether `done` is no longer the check of its board as it is now: the
    /// board, its project's net classes or the rules a check applies changed
    /// since the run (#2399, #4259).
    pub(crate) fn is_drc_stale(&self, done: &DrcDone) -> bool {
        let board = done.path.as_path();
        let revision = self.pcb_revisions.get(board).copied().unwrap_or(0);
        let rules = self.checked_drc_rules_of(self.board_project(board, None));
        done.is_stale(revision, self.net_classes_of_board(board), &rules)
    }

    /// Start a run of the open board at `board` for `asker`, on the board and
    /// its project as they are now; `named` is the project its document
    /// entry names. A run in flight is superseded, so Run DRC asks
    /// `PcbDrc::is_run_drc_running_for` first (#4093).
    pub(crate) fn start_drc(
        &mut self,
        board: &Path,
        named: Option<&Path>,
        asker: DrcAsker,
    ) -> DrcStart {
        let setup = self.drc_setup(self.board_project(board, named));
        let input = DrcInput {
            path: board.to_path_buf(),
            revision: self.pcb_revisions.get(board).copied().unwrap_or(0),
            net_classes: setup.net_classes.clone(),
            rules: Some(self.checked_drc_rules_of(self.board_project(board, named))),
        };
        let generation = match asker {
            DrcAsker::RunDrc => self.begin_pcb_drc(input),
            DrcAsker::Check => self.pcb_drc.begin_check(input),
        };
        DrcStart { generation, setup }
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

    /// [`PcbDrc::abandon`](crate::app::core::checks::drc::PcbDrc::abandon).
    pub(crate) fn abandon_pcb_drc(&mut self, generation: u64) -> bool {
        self.pcb_drc.abandon(generation)
    }

    /// [`PcbDrc::carry_revision`](crate::app::core::checks::drc::PcbDrc::carry_revision).
    pub(crate) fn carry_pcb_drc_revision(&mut self, path: &Path, from: u64, to: u64) {
        self.pcb_drc.carry_revision(path, from, to);
    }
}
