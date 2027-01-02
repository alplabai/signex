//! Opening the dialog, building its table, its edits and Cancel. Apply is in
//! `apply.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_types::schematic::{SchematicSheet, Symbol};

use super::AssignFootprintsMsg;
use super::read::{FootprintRead, ReadInputs, listed_parts, read_parts};
use super::state::{
    AssignFootprintsState, AssignProblem, FootprintOffer, FootprintPart, PartAccess,
};
use crate::app::project_sheets;
use crate::app::{Message, ProjectId, Signex};

/// Why the dialog did not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssignRefusal {
    AlreadyOpen,
    NoSchematic,
}

/// How the sheet a part sits on can be edited here.
#[derive(Clone, Copy)]
enum SheetAccess {
    Open,
    Closed,
    ReadOnly,
}

/// One sheet of the project as the table reads it.
struct ListedSheet<'a> {
    path: PathBuf,
    label: String,
    doc: &'a SchematicSheet,
    access: SheetAccess,
}

impl Signex {
    pub(crate) fn dispatch_assign_footprints_message(
        &mut self,
        msg: AssignFootprintsMsg,
    ) -> Task<Message> {
        use AssignFootprintsMsg as M;
        if let M::Requested = msg {
            return self.open_assign_footprints(Vec::new());
        }
        if let M::RequestedFor(designators) = msg {
            return self.open_assign_footprints(designators);
        }
        if let M::Read { generation, result } = msg {
            return self.assign_footprints_read(generation, &result);
        }
        if let M::ApplyRequested = msg {
            self.apply_footprint_assignments();
            return Task::none();
        }
        if let M::PreviewLoaded {
            generation,
            binding,
            result,
        } = msg
        {
            self.finish_preview_read(generation, binding, result);
            return Task::none();
        }
        let Some(state) = self.ui_state.assign_footprints.as_mut() else {
            return Task::none();
        };
        match msg {
            M::FootprintPicked { row, binding } => state.pick(row, &binding),
            M::TickedPicked(binding) => state.pick_selected(&binding),
            M::RowToggled(row) => state.toggle(row),
            M::AllToggled(on) => state.select_all(on),
            M::SameRowTicked(row) => state.select_same_row(row),
            M::FilterPicked(filter) => state.filter = filter,
            M::FilterEdited(query) => state.query = query,
            M::RowHovered { row, inside } => {
                if inside {
                    state.hovered = Some(row);
                } else if state.hovered == Some(row) {
                    state.hovered = None;
                }
            }
            M::RowPreviewed(row) => {
                if row < state.parts().len() {
                    state.preview_row = Some(row);
                }
            }
            M::PreviewWidthToggled => state.preview_wide = !state.preview_wide,
            M::CancelRequested => {
                self.ui_state.assign_footprints = None;
                return Task::none();
            }
            M::Requested
            | M::RequestedFor(_)
            | M::Read { .. }
            | M::ApplyRequested
            | M::PreviewLoaded { .. } => {}
        }
        // A pick or a click can ask the preview for a footprint not read yet.
        self.assign_footprints_preview_reads()
    }

    /// Open the dialog and start reading the project's sheets; the parts of
    /// `preselect` (designators) are ticked once the read lands.
    pub(crate) fn open_assign_footprints(&mut self, preselect: Vec<String>) -> Task<Message> {
        let project = self.document_state.active_document_project().map(|p| p.id);
        match self.open_assign_footprints_in(preselect, project) {
            Ok(task) => task,
            Err(AssignRefusal::AlreadyOpen) => Task::none(),
            Err(AssignRefusal::NoSchematic) => {
                crate::diagnostics::log_warning(
                    "Assign Footprints: open a schematic first; there are no parts to list.",
                );
                Task::none()
            }
        }
    }

    /// Open the dialog for `project` (`None`: a loose sheet), or say why it
    /// cannot, touching nothing. The root is that project's, with the active
    /// sheet as the fallback only when it belongs to the same project.
    pub(crate) fn open_assign_footprints_in(
        &mut self,
        preselect: Vec<String>,
        project: Option<ProjectId>,
    ) -> Result<Task<Message>, AssignRefusal> {
        if self.ui_state.assign_footprints.is_some() {
            return Err(AssignRefusal::AlreadyOpen);
        }
        let ds = &self.document_state;
        let owner = project.and_then(|id| ds.project_by_id(id));
        let active_project = ds.active_document_project().map(|p| p.id);
        let root = owner
            .and_then(project_sheets::project_root_sheet_path)
            .or_else(|| {
                (active_project == project)
                    .then(|| ds.active_path.clone())
                    .flatten()
            })
            .ok_or(AssignRefusal::NoSchematic)?;
        // Nothing refuses any more, and the sheets are copied next.
        self.apply_text_edit();
        let ds = &self.document_state;
        let owner = project.and_then(|id| ds.project_by_id(id));
        // Only this project's open sheets are copied for the worker (another
        // project's are never read), and a loose sheet's own.
        let open_paths: Vec<PathBuf> = ds
            .engines
            .keys()
            .filter(|path| {
                ds.active_path.as_ref() == Some(*path)
                    || (project.is_some() && ds.document_project(path).map(|p| p.id) == project)
            })
            .cloned()
            .collect();
        let inputs = ReadInputs {
            open: project_sheets::open_sheets_snapshot_of(ds, &open_paths),
            pages: project_sheets::declared_pages(ds),
            root,
            active: ds.active_path.clone(),
            fold: crate::app::state::project_case::fold_of(owner),
        };
        self.interaction_state.context_menu = None;
        self.ui_state.assign_footprints_reads += 1;
        let generation = self.ui_state.assign_footprints_reads;
        let mut state =
            AssignFootprintsState::reading(generation, self.document_state.documents_epoch);
        state.preselect = preselect;
        self.ui_state.assign_footprints = Some(Box::new(state));
        Ok(Task::perform(
            crate::app::path_op_jobs::run_blocking(move || read_parts(&inputs)),
            move |result| {
                Message::from(AssignFootprintsMsg::Read {
                    generation,
                    result: result.map(Arc::new),
                })
            },
        ))
    }

    /// The read finished. A read that an opened or closed sheet made stale
    /// is started again; an answer for a closed or newer dialog is dropped.
    fn assign_footprints_read(
        &mut self,
        generation: u64,
        result: &Result<Arc<FootprintRead>, String>,
    ) -> Task<Message> {
        let epoch = self.document_state.documents_epoch;
        let Some(state) = self.ui_state.assign_footprints.as_ref() else {
            return Task::none();
        };
        if state.generation != generation {
            return Task::none();
        }
        if state.epoch != epoch {
            let preselect = state.preselect.clone();
            self.ui_state.assign_footprints = None;
            return self.open_assign_footprints(preselect);
        }
        let parts = match result {
            Ok(read) => {
                for (path, why) in &read.unreadable {
                    crate::diagnostics::log_warning(format!(
                        "Assign Footprints: sheet '{}' not listed, {why}",
                        path.display()
                    ));
                }
                Ok(self.footprint_parts(read))
            }
            Err(why) => Err(why.clone()),
        };
        let Some(state) = self.ui_state.assign_footprints.as_mut() else {
            return Task::none();
        };
        match parts {
            Ok(parts) => {
                state.show(parts);
                for part in state.unticked_preselect() {
                    crate::diagnostics::log_warning(
                        signex_i18n::t!(
                            self.ui_state.i18n,
                            signex_i18n::ids::COMPARE_BOARD_ASSIGN_FOOTPRINTS_NOT_TICKED,
                            "part" => part
                        )
                        .to_string(),
                    );
                }
            }
            Err(why) => {
                let problem = AssignProblem::ReadFailed(why);
                crate::diagnostics::log_warning(format!(
                    "Assign Footprints: {}",
                    problem.english()
                ));
                state.error = Some(problem);
            }
        }
        self.assign_footprints_preview_reads()
    }

    /// Every listed part of the project, sorted by designator: an open
    /// sheet's from its live document, a closed one's from the read.
    fn footprint_parts(&self, read: &FootprintRead) -> Vec<FootprintPart> {
        let project_dir = self
            .document_state
            .active_document_project()
            .map(|p| p.dir().to_path_buf());
        let mut sheets: Vec<ListedSheet<'_>> = Vec::new();
        for listed in &read.sheets {
            let path = self.resolve_held_spelling(listed.clone());
            let (doc, access): (&SchematicSheet, SheetAccess) =
                match self.document_state.engines.get(&path) {
                    Some(engine) if engine.document().is_read_only() => {
                        (engine.document(), SheetAccess::ReadOnly)
                    }
                    Some(engine) => (engine.document(), SheetAccess::Open),
                    None => match read.closed.get(listed) {
                        Some(sheet) if sheet.is_read_only() => (sheet, SheetAccess::ReadOnly),
                        Some(sheet) => (sheet, SheetAccess::Closed),
                        None => continue,
                    },
                };
            let label = shown(project_dir.as_deref(), &path);
            sheets.push(ListedSheet {
                path,
                label,
                doc,
                access,
            });
        }
        let docs: Vec<&SchematicSheet> = sheets.iter().map(|s| s.doc).collect();
        let mut parts: Vec<FootprintPart> = listed_parts(&docs)
            .iter()
            .map(|units| self.footprint_part(&sheets, units))
            .collect();
        parts.sort_by(|a, b| {
            signex_types::designator::compare_references(&a.designator, &b.designator)
                .then_with(|| a.sheet.cmp(&b.sheet))
        });
        parts
    }

    /// The footprints `symbol`'s library row offers (the Properties list) and
    /// the one it is built with now; `None` when its footprint text was typed
    /// over or its binding is no longer offered. Apply asks again to tell a
    /// part changed since the read. `query_footprint_assignments` answers
    /// with `bound_footprint_of` instead: this list is empty for a row with
    /// one footprint (#4076).
    pub(crate) fn footprint_offers(
        &self,
        symbol: &Symbol,
    ) -> (Vec<FootprintOffer>, Option<String>) {
        let row = self.row_of_placed_symbol(symbol).map(|(_, _, row)| row);
        // `footprint_choices_for` lists the row's footprints first, then at
        // most one extra entry: "(edited)" or "(no longer offered)".
        let offered = row.map_or(0, |row| row.footprint_bindings().len());
        let choices = self.footprint_choices_for(symbol);
        let offers = choices
            .iter()
            .take(offered)
            .map(|c| FootprintOffer {
                binding: c.binding.clone(),
                label: c.label.clone(),
            })
            .collect();
        let current = choices
            .iter()
            .take(offered)
            .find(|c| c.selected)
            .map(|c| c.binding.clone());
        (offers, current)
    }

    /// One part's row: its library row's offers (the Properties list) and
    /// which of them it is built with, read from its first unit. A part with
    /// a unit on a sheet that is not open, or read-only, is read-only whole:
    /// changing only some of its units would give one designator two
    /// footprints.
    fn footprint_part(
        &self,
        sheets: &[ListedSheet<'_>],
        units: &[(usize, &Symbol)],
    ) -> FootprintPart {
        let (first_sheet, symbol) = units[0];
        let mut on_sheets: Vec<usize> = units.iter().map(|(sheet, _)| *sheet).collect();
        on_sheets.dedup();
        let sheet_access = on_sheets
            .iter()
            .map(|&i| sheets[i].access)
            .max_by_key(|access| match access {
                SheetAccess::Open => 0,
                SheetAccess::Closed => 1,
                SheetAccess::ReadOnly => 2,
            })
            .unwrap_or(SheetAccess::Open);
        let sheet_label = on_sheets
            .iter()
            .map(|&i| sheets[i].label.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        // One unit per sheet: `placed_unit_ids` reaches the rest on that sheet.
        let part_units: Vec<(PathBuf, uuid::Uuid)> = on_sheets
            .iter()
            .filter_map(|&i| {
                let unit = units.iter().find(|(sheet, _)| *sheet == i)?;
                Some((sheets[i].path.clone(), unit.1.uuid))
            })
            .collect();
        let row = self.row_of_placed_symbol(symbol).map(|(_, _, row)| row);
        let (offers, current_binding) = self.footprint_offers(symbol);
        let access = match sheet_access {
            SheetAccess::ReadOnly => PartAccess::ReadOnly,
            SheetAccess::Closed => PartAccess::SheetClosed,
            SheetAccess::Open if row.is_none() => {
                if symbol.library_id.is_some() && symbol.row_id.is_some() {
                    PartAccess::RowNotOpen
                } else {
                    PartAccess::NoLink
                }
            }
            SheetAccess::Open if offers.len() < 2 => PartAccess::NoAlternates,
            SheetAccess::Open => PartAccess::Editable,
        };
        FootprintPart {
            sheet: sheets[first_sheet].path.clone(),
            sheet_label,
            symbol_id: symbol.uuid,
            units: part_units,
            designator: symbol.reference.clone(),
            value: symbol.value.clone(),
            row_label: row.map(|row| row.internal_pn.as_str().to_string()),
            row_key: row.and(symbol.library_id.zip(symbol.row_id)),
            current: symbol.footprint.clone(),
            current_binding,
            offers,
            access,
        }
    }
}

/// `path` as the user knows it: relative to the project folder when inside it.
fn shown(project_dir: Option<&Path>, path: &Path) -> String {
    project_dir
        .and_then(|dir| path.strip_prefix(dir).ok())
        .unwrap_or(path)
        .display()
        .to_string()
}
