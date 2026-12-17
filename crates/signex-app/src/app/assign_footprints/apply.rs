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
use crate::app::Signex;

/// One pick on one sheet: the unit that carries it there, the footprint, and
/// the part's designator as the dialog lists it.
struct Pick {
    symbol_id: uuid::Uuid,
    binding: String,
    designator: String,
}

/// One sheet Apply changed, before the whole run is committed.
struct Changed {
    path: PathBuf,
    patch: Option<signex_engine::DocumentPatch>,
}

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
        let mut changed: Vec<Changed> = Vec::new();
        for (path, commands) in planned {
            let Some(engine) = self.document_state.engines.get_mut(&path) else {
                continue;
            };
            let outcome = engine.execute_batch_grouped(commands, Some(group));
            crate::app::Signex::report_engine_warnings(engine, &self.ui_state.i18n);
            match outcome {
                Ok(result) if result.changed => changed.push(Changed {
                    path,
                    patch: result.patch_pair.map(|pair| pair.document),
                }),
                Ok(_) => {}
                Err(error) => {
                    crate::diagnostics::log_error(
                        &format!("Assign Footprints failed on '{}'", path.display()),
                        &anyhow::Error::new(error),
                    );
                    self.roll_back_assignments(group, &changed);
                    return Err(AssignProblem::NotChanged(path));
                }
            }
        }
        self.commit_assignments(group, changed, parts);
        Ok(())
    }

    /// Pop the group's entry off every sheet already changed.
    fn roll_back_assignments(&mut self, group: signex_engine::UndoGroupId, changed: &[Changed]) {
        for done in changed {
            if let Some(engine) = self.document_state.engines.get_mut(&done.path) {
                let discarded = engine.discard_undo_group_top(group);
                // A discard can leave a notice (typed drawing edit dropped).
                crate::app::Signex::report_engine_warnings(engine, &self.ui_state.i18n);
                if let Err(error) = discarded {
                    crate::diagnostics::log_error(
                        &format!(
                            "Assign Footprints: could not put back '{}'",
                            done.path.display()
                        ),
                        &anyhow::Error::new(error),
                    );
                }
            }
        }
    }

    /// Every sheet changed: mark them unsaved, register the group, redraw
    /// and say what happened.
    fn commit_assignments(
        &mut self,
        group: signex_engine::UndoGroupId,
        changed: Vec<Changed>,
        parts: usize,
    ) {
        let active = self.document_state.active_path.clone();
        let mut recorded = crate::app::UndoGroupSheets {
            kind: crate::app::UndoGroupKind::Footprints,
            ..Default::default()
        };
        let (mut active_patch, mut members) = (None, Vec::new());
        for done in &changed {
            recorded.live.push(done.path.clone());
            if active.as_deref() == Some(done.path.as_path()) {
                active_patch = done.patch;
            } else {
                let patch = done.patch.unwrap_or(signex_engine::DocumentPatch::FULL);
                members.push((done.path.clone(), patch));
            }
        }
        let sheets = changed.len();
        // The active sheet's change notes the sheet edit for ERC itself.
        let run = crate::app::state::sheet_change::SheetRun {
            group,
            recorded,
            members,
            notes_edit: sheets > 0,
        };
        self.finish_schematic_mutation(active_patch, Some(run), true, true);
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
