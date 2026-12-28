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
use signex_types::project::{
    BASE_VARIANT, PlacedPart, ProjectData, SheetFit, VariantSettings, is_base_variant,
};

use super::super::{ProjectTabState, VariantRenameDraft};
use super::manager::{OverrideDraft, VariantCell, VariantManagerMsg};
use super::unread::{UnreadEdit, refused_for_unread};
use crate::app::state::ProjectId;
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

    /// Typing moved on to another parameter or another cell: what was typed
    /// is stored, as Enter stores it.
    fn store_variant_draft(&mut self, project_id: ProjectId) {
        store_variant_draft(self, project_id)
    }

    /// Enter in a parameter value: store what was typed; an empty value is
    /// the Base value again.
    fn submit_variant_override(&mut self, project_id: ProjectId, cell: VariantCell) {
        submit_variant_override(self, project_id, cell)
    }

    fn set_variant_override(
        &mut self,
        project_id: ProjectId,
        cell: VariantCell,
        parameter: String,
        value: Option<String>,
    ) {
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
            app.store_variant_draft(project_id);
            if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
                tab.variant_manager.cell = Some(cell);
                tab.variant_manager.draft = None;
            }
        }
        VariantManagerMsg::FitPicked { cell, fitted } => {
            app.pick_variant_fit(project_id, cell, fitted);
        }
        VariantManagerMsg::OverrideEdited { parameter, text } => {
            let moved_on = app
                .variant_draft(project_id)
                .is_some_and(|draft| draft.parameter != parameter);
            if moved_on {
                app.store_variant_draft(project_id);
            }
            if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
                tab.variant_manager.draft = Some(OverrideDraft { parameter, text });
            }
        }
        VariantManagerMsg::OverrideSubmitted { cell } => {
            app.submit_variant_override(project_id, cell);
        }
        VariantManagerMsg::OverrideReset { cell, parameter } => {
            app.set_variant_override(project_id, cell, parameter, None);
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

fn store_variant_draft(app: &mut Signex, project_id: ProjectId) {
    let cell = app
        .document_view
        .project_tabs
        .get(&project_id)
        .filter(|tab| tab.variant_manager.draft.is_some())
        .and_then(|tab| tab.variant_manager.cell.clone());
    if let Some(cell) = cell {
        app.submit_variant_override(project_id, cell);
    }
}

fn submit_variant_override(app: &mut Signex, project_id: ProjectId, cell: VariantCell) {
    let Some(draft) = app
        .document_view
        .project_tabs
        .get_mut(&project_id)
        .and_then(|tab| tab.variant_manager.draft.take())
    else {
        return;
    };
    let value = Some(draft.text).filter(|text| !text.trim().is_empty());
    app.set_variant_override(project_id, cell, draft.parameter, value);
}

fn set_variant_override(
    app: &mut Signex,
    project_id: ProjectId,
    cell: VariantCell,
    parameter: String,
    value: Option<String>,
) {
    let Some(variant) = cell.variant else {
        return;
    };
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
}

fn duplicate_variant(app: &mut Signex, project_id: ProjectId, from: Option<String>) -> bool {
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

/// The fit `from`'s sheets give each part of `matrix` (a parts read, no
/// settings over it) where it differs from Base: what Duplicate copies.
pub(super) fn sheet_fits_in(matrix: &VariantMatrix, from: Option<&str>) -> Vec<SheetFit> {
    let Some(column) = matrix.column(from) else {
        return Vec::new();
    };
    matrix
        .rows
        .iter()
        .filter(|row| {
            row.fitted
                .get(column)
                .is_some_and(|&f| f != row.base_fitted())
        })
        .map(|row| SheetFit {
            designator: row.designator.clone(),
            part: row.link.clone(),
            fitted: !row.base_fitted(),
        })
        .collect()
}

/// Whether picking `picked` for `placed` in `variant` repeats what is there:
/// the settings give the part no fit of its own and its sheets (`matrix`, a
/// parts read) fit it as `picked` already. Such a pick records nothing.
pub(super) fn fit_repeats_sheets(
    settings: &VariantSettings,
    matrix: &VariantMatrix,
    variant: Option<&str>,
    placed: PlacedPart<'_>,
    picked: bool,
) -> bool {
    if settings
        .part(variant, placed)
        .is_some_and(|own| own.fitted.is_some())
    {
        return false;
    }
    let sheets = matrix.column(variant).and_then(|column| {
        let row = matrix
            .rows
            .iter()
            .find(|row| row.designator == placed.designator)?;
        row.fitted.get(column).copied()
    });
    sheets == Some(picked)
}

/// The first free "<from> copy", then "<from> copy 2", ... in the language
/// of `i18n`; `None` when no candidate is a name the project may take.
pub(super) fn copy_name(data: &ProjectData, from: &str, i18n: &I18n) -> Option<String> {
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
