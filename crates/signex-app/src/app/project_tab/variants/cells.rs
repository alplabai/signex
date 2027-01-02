//! The Variant Manager tab's edits (mockup row 32): a cell's fit, a part's
//! parameter values in a variant, Duplicate and Set as default. Each goes
//! through an engine section command and is one undo step of the General
//! history; a refused one shows its reason and records nothing. Selecting a
//! cell is view state only. A cell edit names the placed part from the parts
//! read, so the setting stays on it through a re-annotation.

use signex_engine::ProjectSectionCommand;
use signex_i18n::{I18n, ids};
use signex_output::VariantMatrix;
use signex_types::pcb::SymbolLink;
use signex_types::project::{BASE_VARIANT, PlacedPart, ProjectData, SheetFit, is_base_variant};

use super::super::{ProjectTabState, VariantRenameDraft};
use super::UnreadEdit;
use super::edit_gate::{read_after_part_edit, refused_to_edit_parts, refused_to_store};
use super::manager::{OverrideDraft, VariantCell, VariantManagerMsg};
use super::unread::{refused_behind_switch, refused_for_unread};
use crate::app::state::ProjectId;
use crate::app::state::variant_parts::{fit_repeats_sheets, sheet_fits_in};
use crate::app::{Message, Signex};

impl Signex {
    pub(in crate::app::project_tab) fn dispatch_variant_manager(
        &mut self,
        project_id: ProjectId,
        msg: VariantManagerMsg,
    ) -> iced::Task<Message> {
        dispatch_variant_manager(self, project_id, msg)
    }

    /// Apply one Variant Manager edit; a refusal is shown in the list.
    pub(super) fn apply_variant_manager_edit(
        &mut self,
        project_id: ProjectId,
        command: &ProjectSectionCommand,
    ) -> bool {
        apply_variant_manager_edit(self, project_id, command)
    }

    /// The parts read of the project's tab, whether or not it still holds.
    pub(super) fn variant_read(&self, project_id: ProjectId) -> Option<&VariantMatrix> {
        variant_read(self, project_id)
    }

    /// The placed part the parts read lists under `designator`.
    fn variant_part_link(&self, project_id: ProjectId, designator: &str) -> Option<SymbolLink> {
        variant_part_link(self, project_id, designator)
    }

    fn variant_draft(&self, project_id: ProjectId) -> Option<&OverrideDraft> {
        variant_draft(self, project_id)
    }

    /// The Fitting switch. Picking the fit the sheets already give a cell
    /// that sets none of its own changes nothing and records nothing.
    fn pick_variant_fit(&mut self, project_id: ProjectId, cell: VariantCell, fitted: Option<bool>) {
        pick_variant_fit(self, project_id, cell, fitted)
    }

    /// Whether `cell` sets no fit of its own and its sheets fit it as
    /// `picked` already.
    fn repeats_sheet_fit(
        &self,
        project_id: ProjectId,
        cell: &VariantCell,
        part: Option<&SymbolLink>,
        picked: bool,
    ) -> bool {
        repeats_sheet_fit(self, project_id, cell, part, picked)
    }

    /// `text` typed for `parameter` of the selected cell. The draft keeps the
    /// part it was begun for; typing in another parameter stores the first.
    fn type_variant_override(&mut self, project_id: ProjectId, parameter: String, text: String) {
        type_variant_override(self, project_id, parameter, text)
    }

    /// Typing moved on to another parameter or another cell: what was typed
    /// is stored, as Enter stores it. False when that is refused
    /// (`edit_gate`): the box keeps what was typed.
    fn store_variant_draft(&mut self, project_id: ProjectId) -> bool {
        store_variant_draft(self, project_id)
    }

    /// Enter in a parameter value: store what was typed; an empty value is
    /// the Base value again. False as [`Self::store_variant_draft`].
    fn submit_variant_override(&mut self, project_id: ProjectId, cell: VariantCell) -> bool {
        submit_variant_override(self, project_id, cell)
    }

    /// False when refused (`edit_gate`).
    fn set_variant_override(
        &mut self,
        project_id: ProjectId,
        cell: VariantCell,
        parameter: String,
        value: Option<String>,
    ) -> bool {
        set_variant_override(self, project_id, cell, parameter, value)
    }

    /// Duplicate: add a copy of `from` (`None` is Base) under the first free
    /// "<name> copy", carrying the fits its sheets give it, then select the
    /// copy and open its name. Refused while the parts read does not hold,
    /// so the copy never misses a fit the sheets set. True when refused
    /// for an unread sheet.
    fn duplicate_variant(&mut self, project_id: ProjectId, from: Option<String>) -> bool {
        duplicate_variant(self, project_id, from)
    }
}

fn dispatch_variant_manager(
    app: &mut Signex,
    project_id: ProjectId,
    msg: VariantManagerMsg,
) -> iced::Task<Message> {
    match msg {
        VariantManagerMsg::CellSelected(cell) => {
            let is_edit = app.variant_draft(project_id).is_some();
            if app.store_variant_draft(project_id)
                && let Some(tab) = app.document_view.project_tabs.get_mut(&project_id)
            {
                tab.variant_manager.cell = Some(cell);
                tab.variant_manager.draft = None;
            }
            if is_edit {
                return read_after_part_edit(app, project_id);
            }
        }
        VariantManagerMsg::FitPicked { cell, fitted } => {
            app.pick_variant_fit(project_id, cell, fitted);
            return read_after_part_edit(app, project_id);
        }
        VariantManagerMsg::OverrideEdited { parameter, text } => {
            // Typing in another parameter stores the first: a part edit.
            let is_edit = app
                .variant_draft(project_id)
                .is_some_and(|draft| draft.parameter != parameter);
            app.type_variant_override(project_id, parameter, text);
            if is_edit {
                return read_after_part_edit(app, project_id);
            }
        }
        VariantManagerMsg::OverrideSubmitted { cell } => {
            app.submit_variant_override(project_id, cell);
            return read_after_part_edit(app, project_id);
        }
        VariantManagerMsg::OverrideCancelled => {
            if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
                tab.variant_manager.draft = None;
                tab.variant_edit_refused = None;
            }
        }
        VariantManagerMsg::OverrideReset { cell, parameter } => {
            app.set_variant_override(project_id, cell, parameter, None);
            return read_after_part_edit(app, project_id);
        }
        VariantManagerMsg::DuplicateRequested { from } => {
            // Refused for an unread sheet: read again, so a sheet repaired
            // on disk since is taken and the next try allowed (#4221).
            let refused = app.duplicate_variant(project_id, from);
            return app.read_variant_parts(project_id, refused);
        }
        VariantManagerMsg::DefaultPicked { name } => {
            let command = ProjectSectionCommand::SetDefaultVariant { name };
            app.apply_variant_manager_edit(project_id, &command);
        }
        VariantManagerMsg::ChannelPartToggled { part } => {
            app.toggle_channel_part(project_id, part);
        }
        VariantManagerMsg::ChannelPartFitPicked {
            variant,
            part,
            fitted,
        } => {
            if app.pick_channel_part_fit(project_id, variant, &part, fitted) {
                return app.read_variant_parts(project_id, true);
            }
            return read_after_part_edit(app, project_id);
        }
        VariantManagerMsg::SettingsOpened => app.open_variant_settings(project_id),
        VariantManagerMsg::SettingsClosed => app.close_variant_settings(project_id),
        VariantManagerMsg::NotFittedStylePicked { style } => {
            let command = ProjectSectionCommand::SetNotFittedStyle { style };
            app.apply_variant_manager_edit(project_id, &command);
        }
        VariantManagerMsg::CompareOpened => app.open_variant_compare(project_id),
        VariantManagerMsg::CompareSidePicked { from, name } => {
            app.pick_compare_side(project_id, from, name);
        }
        VariantManagerMsg::CompareSwapped => app.swap_compare_sides(project_id),
        VariantManagerMsg::CompareClosed => app.close_variant_compare(project_id),
        VariantManagerMsg::BomRequested { variant } => {
            return app.open_variant_bom(project_id, variant);
        }
        VariantManagerMsg::AlternateRequested { cell } => {
            return app.open_alternate_of_cell(project_id, &cell);
        }
        VariantManagerMsg::ComparedPartClicked {
            designator,
            link,
            channel,
        } => return app.probe_compared_part(project_id, &designator, link, channel),
    }
    iced::Task::none()
}

fn apply_variant_manager_edit(
    app: &mut Signex,
    project_id: ProjectId,
    command: &ProjectSectionCommand,
) -> bool {
    let outcome = app.apply_project_section(project_id, command);
    let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) else {
        return false;
    };
    tab.variant_problem = outcome.as_ref().err().cloned();
    if matches!(outcome, Ok(true)) {
        tab.variant_unread_refused = None;
        tab.variant_edit_refused = None;
    }
    matches!(outcome, Ok(true))
}

fn variant_read(app: &Signex, project_id: ProjectId) -> Option<&VariantMatrix> {
    let tab = app.document_view.project_tabs.get(&project_id)?;
    tab.variant_parts.as_deref()?.as_ref().ok()
}

fn variant_part_link(app: &Signex, project_id: ProjectId, designator: &str) -> Option<SymbolLink> {
    let matrix = app.variant_read(project_id)?;
    let row = matrix
        .rows
        .iter()
        .find(|row| row.designator == designator)?;
    row.link.clone()
}

fn variant_draft(app: &Signex, project_id: ProjectId) -> Option<&OverrideDraft> {
    let tab = app.document_view.project_tabs.get(&project_id)?;
    tab.variant_manager.draft.as_ref()
}

fn pick_variant_fit(
    app: &mut Signex,
    project_id: ProjectId,
    cell: VariantCell,
    fitted: Option<bool>,
) {
    let Some(variant) = cell.variant.clone() else {
        return;
    };
    if refused_to_edit_parts(app, project_id) {
        return;
    }
    let part = app.variant_part_link(project_id, &cell.designator);
    if let Some(picked) = fitted
        && app.repeats_sheet_fit(project_id, &cell, part.as_ref(), picked)
    {
        return;
    }
    let command = ProjectSectionCommand::SetVariantPartFit {
        variant,
        designator: cell.designator,
        part,
        fitted,
    };
    app.apply_variant_manager_edit(project_id, &command);
}

fn repeats_sheet_fit(
    app: &Signex,
    project_id: ProjectId,
    cell: &VariantCell,
    part: Option<&SymbolLink>,
    picked: bool,
) -> bool {
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return false;
    };
    let Some(matrix) = app.variant_read(project_id) else {
        return false;
    };
    let placed = PlacedPart::new(&cell.designator, part);
    fit_repeats_sheets(
        &project.data.variant_settings,
        matrix,
        cell.variant.as_deref(),
        placed,
        picked,
    )
}

fn type_variant_override(app: &mut Signex, project_id: ProjectId, parameter: String, text: String) {
    let begun = (app.variant_draft(project_id)).map(|draft| draft.parameter == parameter);
    if begun == Some(false) && !app.store_variant_draft(project_id) {
        return;
    }
    let (part, was_refused) = match app.variant_draft(project_id) {
        Some(draft) => (draft.part.clone(), draft.was_refused),
        None => (selected_part_link(app, project_id), false),
    };
    if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        tab.variant_manager.draft = Some(OverrideDraft {
            parameter,
            text,
            part,
            was_refused,
        });
    }
}

/// The placed part of the selected cell, as the parts read shown lists it.
fn selected_part_link(app: &Signex, project_id: ProjectId) -> Option<SymbolLink> {
    let tab = app.document_view.project_tabs.get(&project_id)?;
    let cell = tab.variant_manager.cell.as_ref()?;
    app.variant_part_link(project_id, &cell.designator)
}

fn store_variant_draft(app: &mut Signex, project_id: ProjectId) -> bool {
    let cell = app
        .document_view
        .project_tabs
        .get(&project_id)
        .filter(|tab| tab.variant_manager.draft.is_some())
        .and_then(|tab| tab.variant_manager.cell.clone());
    cell.is_none_or(|cell| app.submit_variant_override(project_id, cell))
}

fn submit_variant_override(app: &mut Signex, project_id: ProjectId, cell: VariantCell) -> bool {
    let Some(draft) = app.variant_draft(project_id).cloned() else {
        return true;
    };
    if cell.variant.is_some() && refused_to_store(app, project_id, &cell, &draft) {
        return false;
    }
    let value = Some(draft.text).filter(|text| !text.trim().is_empty());
    app.set_variant_override(project_id, cell, draft.parameter, value)
}

fn set_variant_override(
    app: &mut Signex,
    project_id: ProjectId,
    cell: VariantCell,
    parameter: String,
    value: Option<String>,
) -> bool {
    let Some(variant) = cell.variant else {
        // A Base cell takes no value: what was typed is dropped.
        if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
            tab.variant_manager.draft = None;
        }
        return true;
    };
    if refused_to_edit_parts(app, project_id) {
        return false;
    }
    let command = ProjectSectionCommand::SetVariantPartParameter {
        variant,
        part: app.variant_part_link(project_id, &cell.designator),
        designator: cell.designator,
        parameter,
        value,
    };
    app.apply_variant_manager_edit(project_id, &command);
    if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        tab.variant_manager.draft = None;
    }
    true
}

fn duplicate_variant(app: &mut Signex, project_id: ProjectId, from: Option<String>) -> bool {
    if refused_behind_switch(app, project_id) {
        return false;
    }
    // A copy of Base takes no sheet fit, so an unread sheet leaves it whole.
    let copies_sheet_fits = from.as_deref().is_some_and(|from| !is_base_variant(from));
    if copies_sheet_fits && refused_for_unread(app, project_id, UnreadEdit::Duplicate) {
        return true;
    }
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return false;
    };
    let tab = app.document_view.project_tabs.get(&project_id);
    let Some(sheet_fits) = tab
        .and_then(|tab| sheet_fits_of(tab, project, app.document_state.sheet_content_epoch, &from))
    else {
        return false;
    };
    let source = from.clone().unwrap_or_else(|| BASE_VARIANT.to_string());
    let Some(name) = copy_name(&project.data, &source, &app.ui_state.i18n) else {
        return false;
    };
    let command = ProjectSectionCommand::DuplicateVariant {
        from: source,
        name: name.clone(),
        sheet_fits,
    };
    if app.apply_variant_manager_edit(project_id, &command)
        && let Some(tab) = app.document_view.project_tabs.get_mut(&project_id)
    {
        tab.variant_selected = Some(name.clone());
        tab.variant_rename = Some(VariantRenameDraft {
            from: name.clone(),
            text: name,
        });
    }
    false
}

/// The fit `from`'s sheets give each part where it differs from Base, from
/// the parts read; `None` while no read holds for the project as it is.
fn sheet_fits_of(
    tab: &ProjectTabState,
    project: &crate::app::state::LoadedProject,
    sheet_epoch: u64,
    from: &Option<String>,
) -> Option<Vec<SheetFit>> {
    let matrix = tab.variant_parts.as_deref()?.as_ref().ok()?;
    if !super::read_holds(tab, matrix, project, sheet_epoch) {
        return None;
    }
    Some(sheet_fits_in(matrix, from.as_deref()))
}

/// The first free "<from> copy", then "<from> copy 2", ... in the language
/// of `i18n`; `None` when no candidate is a name the project may take.
pub(crate) fn copy_name(data: &ProjectData, from: &str, i18n: &I18n) -> Option<String> {
    let from = if is_base_variant(from) {
        i18n.message_plain(ids::PROJECT_VARIANTS_BASE, &[])
    } else {
        from.to_string()
    };
    let first = i18n.message_plain(
        ids::VARIANT_MANAGER_COPY_NAME,
        &[("name", from.as_str().into())],
    );
    std::iter::once(first)
        .chain((2..=data.variant_definitions.len() + 2).map(|n| {
            i18n.message_plain(
                ids::VARIANT_MANAGER_COPY_NAME_N,
                &[("name", from.as_str().into()), ("n", n.into())],
            )
        }))
        .find(|name| data.check_variant_name(name, None).is_ok())
}
