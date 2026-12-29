//! Apply: every picked footprint, on every open sheet, as one undo group.
//!
//! Each change is checked again against the part's live document and its own
//! library row (`footprint_binding_commands`, the Properties path). A part
//! with units on several sheets is changed on each of them. All sheets change
//! in one `update`; a sheet that refuses puts every earlier one back, so
//! nothing is left half applied. Only open sheets are changed and nothing is
//! written to disk; the user saves.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::state::AssignProblem;
use crate::app::state::sheet_group::{GroupRules, OnRefusal, SheetGroupRun};
use crate::app::{Signex, UndoGroupKind, UndoGroupSheets};

/// One pick on one sheet: the unit that carries it there, the footprint, and
/// the part's designator as the dialog lists it.
struct Pick {
    symbol_id: uuid::Uuid,
    binding: String,
    designator: String,
}

const ASSIGN_RULES: GroupRules = GroupRules {
    on_refusal: OnRefusal::PutAllBack,
    says_notices: true,
    records_clean: false,
};

impl Signex {
    /// `assign_footprint` (#2937): `binding` for each `(part, designator)`
    /// of the open sheet `sheet`, through Apply's own checks and undo group,
    /// all or nothing.
    pub(crate) fn assign_footprint_on_sheet(
        &mut self,
        sheet: &std::path::Path,
        parts: &[(uuid::Uuid, String)],
        binding: &str,
    ) -> Result<(), AssignProblem> {
        let picks = parts
            .iter()
            .map(|(symbol_id, designator)| Pick {
                symbol_id: *symbol_id,
                binding: binding.to_string(),
                designator: designator.clone(),
            })
            .collect();
        self.assign_across_sheets(BTreeMap::from([(sheet.to_path_buf(), picks)]), parts.len())
    }

    /// Apply the dialog's picks. On success the dialog closes; on a refusal
    /// it stays open with the reason, and no sheet is changed.
    pub(super) fn apply_footprint_assignments(&mut self) {
        let Some(state) = self.ui_state.assign_footprints.as_ref() else {
            return;
        };
        if !state.can_apply() {
            return;
        }
        if let Some(stale) = self.first_stale_part(state) {
            crate::diagnostics::log_warning(format!("Assign Footprints: {}", stale.english()));
            if let Some(state) = self.ui_state.assign_footprints.as_mut() {
                state.error = Some(stale);
            }
            return;
        }
        let Some(state) = self.ui_state.assign_footprints.as_ref() else {
            return;
        };
        let changes = state.changes();
        let mut by_sheet: BTreeMap<PathBuf, Vec<Pick>> = BTreeMap::new();
        for (index, binding) in &changes {
            let part = &state.parts()[*index];
            for (sheet, symbol_id) in &part.units {
                by_sheet.entry(sheet.clone()).or_default().push(Pick {
                    symbol_id: *symbol_id,
                    binding: binding.clone(),
                    designator: part.designator.clone(),
                });
            }
        }
        match self.assign_across_sheets(by_sheet, changes.len()) {
            Ok(()) => self.ui_state.assign_footprints = None,
            Err(problem) => {
                crate::diagnostics::log_warning(format!(
                    "Assign Footprints: {}",
                    problem.english()
                ));
                if let Some(state) = self.ui_state.assign_footprints.as_mut() {
                    state.error = Some(problem);
                }
            }
        }
    }

    /// The first editable part whose footprint changed on its open sheet
    /// since the read (Properties, an undo, a typed footprint): the dialog
    /// would apply over a state it never showed, so Apply refuses. The
    /// dialog is not a blocking modal, so the editor stays usable behind it.
    fn first_stale_part(&self, state: &super::AssignFootprintsState) -> Option<AssignProblem> {
        state
            .parts()
            .iter()
            .filter(|part| part.access == super::PartAccess::Editable)
            .find(|part| {
                let Some(engine) = self.document_state.engines.get(&part.sheet) else {
                    return false;
                };
                let Some(live) = engine
                    .document()
                    .symbols
                    .iter()
                    .find(|s| s.uuid == part.symbol_id)
                else {
                    return false;
                };
                live.footprint != part.current
                    || self.footprint_offers(live).1 != part.current_binding
            })
            .map(|part| AssignProblem::Stale(part.designator.clone()))
    }

    /// Change every sheet of `by_sheet`, all or nothing.
    fn assign_across_sheets(
        &mut self,
        by_sheet: BTreeMap<PathBuf, Vec<Pick>>,
        parts: usize,
    ) -> Result<(), AssignProblem> {
        // Build every sheet's commands before any sheet changes.
        let mut planned = Vec::new();
        for (path, picks) in by_sheet {
            // An extension's lease hook (#3076): its reason is in Messages.
            if self
                .refuse_if_leased(&path, crate::extension::EditKind::Edit)
                .is_some()
            {
                return Err(AssignProblem::NotChanged(path));
            }
            let Some(engine) = self.document_state.engines.get(&path) else {
                return Err(AssignProblem::SheetClosed(path));
            };
            let doc = engine.document();
            if doc.is_read_only() {
                return Err(AssignProblem::ReadOnly(path));
            }
            let mut commands = Vec::new();
            for pick in &picks {
                let mine = self
                    .footprint_binding_commands(doc, pick.symbol_id, &pick.binding)
                    .map_err(|refusal| AssignProblem::Refused {
                        reference: refused_part(&refusal.reference, &pick.designator),
                        why: refusal.why.to_string(),
                    })?;
                commands.extend(mine);
            }
            planned.push((path, commands));
        }

        let group = self.mint_undo_group();
        let mut run = SheetGroupRun::new(group, ASSIGN_RULES);
        for (path, commands) in planned {
            let ran = self.run_group_sheet(&mut run, "Assign Footprints", &path, false, commands);
            if ran.is_err() {
                return Err(AssignProblem::NotChanged(path));
            }
        }
        self.finish_assignments(run, parts);
        Ok(())
    }

    /// Every sheet changed: land the run and say what happened.
    fn finish_assignments(&mut self, run: SheetGroupRun, parts: usize) {
        let sheets = run.paths().len();
        let recorded = UndoGroupSheets {
            kind: UndoGroupKind::Footprints,
            ..Default::default()
        };
        self.land_group(run, recorded, sheets > 0);
        if sheets == 0 {
            crate::diagnostics::log_info(
                "Assign Footprints: nothing changed; every part already had its footprint.",
            );
            return;
        }
        self.refresh_panel_ctx();
        crate::diagnostics::log_info(format!(
            "Assign Footprints: {parts} part{} on {sheets} sheet{} changed; save to keep them.",
            if parts == 1 { "" } else { "s" },
            if sheets == 1 { "" } else { "s" },
        ));
    }
}

/// The part a refusal names: the engine's designator, else (a part no
/// longer on its sheet has none) the one the dialog listed.
fn refused_part(reference: &str, listed: &str) -> String {
    if reference.trim().is_empty() {
        listed.to_string()
    } else {
        reference.to_string()
    }
}
