//! The schematic half of a board footprint swap (#2366): the linked part of
//! each swapped footprint takes the new footprint the way Update PCB's
//! Choose footprint sets it (#2371), so a later Update PCB stays quiet. The
//! sheet edits share one undo group with the board step.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_library::PrimitiveRef;
use signex_types::pcb::SymbolLink;
use uuid::Uuid;

use crate::app::core::undo_groups::{BOARDS_TURN, OtherMembers};
use crate::app::state::sheet_group::{GroupRules, OnRefusal, SheetGroupRun};
use crate::app::{Signex, UndoGroupKind, UndoGroupSheets};
use crate::extension::EditKind;
use crate::ignore::IgnoreResult;
use crate::library::place::lib_id_of;

/// Why a linked part kept its footprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotUpdated {
    /// No open sheet holds the part.
    SheetNotOpen,
    /// Its sheet opened read-only.
    SheetReadOnly,
    /// An installed extension's lease hook refused the sheet's edit (#3076):
    /// its refusal line.
    HeldElsewhere(String),
}

/// The sheet edits of a swap, and the parts left as they were.
#[derive(Debug, Default)]
pub(super) struct LinkedPlan {
    /// The commands to run on each open sheet.
    pub sheets: BTreeMap<PathBuf, Vec<signex_engine::Command>>,
    /// Designators of the parts not updated, with why.
    pub not_updated: Vec<(String, NotUpdated)>,
}

const LINKED_RULES: GroupRules = GroupRules {
    on_refusal: OnRefusal::LeaveSheet,
    says_notices: true,
    records_clean: false,
};

impl Signex {
    /// The sheet commands that give each linked part `footprint`: a binding
    /// of its library row when the row offers it, else the footprint named
    /// by its library key. `links` are the designator and link of each
    /// swapped footprint that has one.
    pub(super) fn plan_linked_footprints(
        &self,
        links: &[(String, SymbolLink)],
        footprint: PrimitiveRef,
    ) -> LinkedPlan {
        plan_linked_footprints(self, links, footprint)
    }

    /// The open sheet holding the part `link` names, and the unit found
    /// there. Of several files with the unit (a reused sheet), the one the
    /// link's placement shows.
    pub(super) fn linked_part_sheet(&self, link: &SymbolLink) -> Option<(PathBuf, Uuid)> {
        linked_part_sheet(self, link)
    }

    /// Run each sheet's commands as a step of `group`. A sheet whose step
    /// fails is left as it was and named in Messages under `what`, the
    /// command's name. The board step comes next: refused, the caller puts
    /// the run back (`put_group_back`).
    pub(super) fn run_linked_footprints(
        &mut self,
        sheets: BTreeMap<PathBuf, Vec<signex_engine::Command>>,
        group: signex_engine::UndoGroupId,
        what: &str,
    ) -> SheetGroupRun {
        run_linked_footprints(self, sheets, group, what)
    }

    /// The changed sheets read unsaved, the one in view is redrawn, and the
    /// group is recorded with the board, as a `kind` step, so one Undo moves
    /// them all.
    pub(super) fn land_linked_footprints(
        &mut self,
        run: SheetGroupRun,
        board: PathBuf,
        kind: UndoGroupKind,
    ) {
        land_linked_footprints(self, run, board, kind)
    }
}

fn plan_linked_footprints(
    app: &Signex,
    links: &[(String, SymbolLink)],
    footprint: PrimitiveRef,
) -> LinkedPlan {
    let binding = lib_id_of(&footprint);
    let mut plan = LinkedPlan::default();
    for (designator, link) in links {
        let Some((path, part)) = app.linked_part_sheet(link) else {
            plan.not_updated
                .push((designator.clone(), NotUpdated::SheetNotOpen));
            continue;
        };
        let Some(doc) = app.document_state.engines.get(&path).map(|e| e.document()) else {
            continue;
        };
        if doc.is_read_only() {
            plan.not_updated
                .push((designator.clone(), NotUpdated::SheetReadOnly));
            continue;
        }
        if let Some((_, line)) = app.lease_refusal_line(&path, EditKind::Edit) {
            plan.not_updated
                .push((designator.clone(), NotUpdated::HeldElsewhere(line)));
            continue;
        }
        let commands = app
            .footprint_binding_commands(doc, part, &binding)
            .unwrap_or_else(|_| {
                signex_engine::placed_unit_ids(doc, part)
                    .into_iter()
                    .map(|symbol_id| signex_engine::Command::UpdateSymbolFootprint {
                        symbol_id,
                        footprint: binding.clone(),
                    })
                    .collect()
            });
        plan.sheets.entry(path).or_default().extend(commands);
    }
    plan
}

fn linked_part_sheet(app: &Signex, link: &SymbolLink) -> Option<(PathBuf, Uuid)> {
    let unit_in = |path: &PathBuf| {
        let doc = app.document_state.engines.get(path)?.document();
        link.units
            .iter()
            .copied()
            .find(|unit| doc.symbols.iter().any(|s| s.uuid == *unit))
    };
    let mut candidates: Vec<(PathBuf, Uuid)> = app
        .document_state
        .engines
        .keys()
        .filter_map(|path| unit_in(path).map(|unit| (path.clone(), unit)))
        .collect();
    candidates.sort();
    let first = candidates.first()?.clone();
    let placed: Vec<PathBuf> = app
        .hierarchy_describing(&first.0)
        .map(|(h, _)| {
            h.paths_at(&link.sheet)
                .into_iter()
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    Some(
        candidates
            .into_iter()
            .find(|(path, _)| placed.contains(path))
            .unwrap_or(first),
    )
}

fn run_linked_footprints(
    app: &mut Signex,
    sheets: BTreeMap<PathBuf, Vec<signex_engine::Command>>,
    group: signex_engine::UndoGroupId,
    what: &str,
) -> SheetGroupRun {
    let mut run = SheetGroupRun::new(group, LINKED_RULES);
    for (path, commands) in sheets {
        app.run_group_sheet(&mut run, what, &path, false, commands)
            .ignore("Messages names the sheet, and the run goes on without it");
    }
    run
}

fn land_linked_footprints(
    app: &mut Signex,
    run: SheetGroupRun,
    board: PathBuf,
    kind: UndoGroupKind,
) {
    let recorded = UndoGroupSheets {
        kind,
        others: OtherMembers::of(BOARDS_TURN, vec![board]),
        ..Default::default()
    };
    app.land_group(run, recorded, true);
}
