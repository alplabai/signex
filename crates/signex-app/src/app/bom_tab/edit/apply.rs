//! Writing an edit of the table into the project.
//!
//! A cell edit sets one parameter on every part of the line through the
//! Parameter Manager's own writer (`apply_parameter_commands`): one undo step
//! across the sheets, all or nothing, written when the sheets are saved. A
//! part on a sheet that is not open is refused with a Messages line naming
//! the sheet (the Parameter Manager's wording): open it and edit again. A
//! held sheet refuses with the extension's lease reason. The approved list is
//! one step of the project's General history.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use iced::Task;
use signex_engine::{Command, ProjectBomCommand};
use signex_i18n::{ids, t};
use signex_output::bom::studio::StudioLine;
use signex_types::project::{BomAlternateProblem, bom_line_key, bom_mpn_key};
use signex_types::schematic::{MPN_FIELDS, SchematicSheet, Symbol};
use uuid::Uuid;

use super::state::EditField;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::extension::EditKind;

/// The key `field` is written under on `symbol`: the one the part already
/// carries (a filled one first), else the field's own name.
pub(super) fn field_key(symbol: Option<&Symbol>, field: EditField) -> String {
    static MPN_NAMES: [&str; 3] = MPN_FIELDS;
    static SUPPLIER_NAMES: [&str; 1] = ["Supplier"];
    let (names, own) = match field {
        EditField::Mpn => (&MPN_NAMES[..], "MPN"),
        EditField::Supplier => (&SUPPLIER_NAMES[..], "Supplier"),
    };
    if let Some(symbol) = symbol {
        let carried = |filled: bool| {
            names.iter().find_map(|wanted| {
                symbol
                    .fields
                    .iter()
                    .find(|(key, value)| {
                        key.eq_ignore_ascii_case(wanted) && (!filled || !value.trim().is_empty())
                    })
                    .map(|(key, _)| key.clone())
            })
        };
        if let Some(key) = carried(true).or_else(|| carried(false)) {
            return key;
        }
    }
    own.to_string()
}

/// Whether a line can keep an approved list: its id is a line key.
pub(in crate::app::bom_tab) fn is_keyed(line: &str) -> bool {
    bom_line_key(line).is_ok()
}

/// Whether the line is named by the library row its parts were placed from
/// (not by its MPN, nor by its designators): its MPN comes from that part.
fn is_library_line(id: &str) -> bool {
    !id.starts_with(signex_types::project::MPN_LINE_PREFIX) && !id.starts_with("refs:")
}

/// The id a line has once its MPN is `text`, for a line named by its MPN.
pub(in crate::app::bom_tab) fn id_after_mpn(old: &str, text: &str) -> Option<String> {
    (old.starts_with(signex_types::project::MPN_LINE_PREFIX) && !text.trim().is_empty()).then(
        || {
            format!(
                "{}{}",
                signex_types::project::MPN_LINE_PREFIX,
                bom_mpn_key(text)
            )
        },
    )
}

/// The id `line` has once its MPN is `text` (#3715): `mpn:` and the MPN, or,
/// for a line named by its MPN whose MPN is cleared, `refs:` and its
/// designators. `None` for a library line, or when nothing changes kind.
fn line_id_after_mpn(line: &StudioLine, text: &str) -> Option<String> {
    if is_library_line(&line.id) {
        return None;
    }
    if !text.trim().is_empty() {
        let key = bom_mpn_key(text);
        return Some(format!("{}{key}", signex_types::project::MPN_LINE_PREFIX));
    }
    line.id
        .starts_with(signex_types::project::MPN_LINE_PREFIX)
        .then(|| {
            format!(
                "{}{}",
                signex_types::project::REFS_LINE_PREFIX,
                line.designators.join(",")
            )
        })
}

impl Signex {
    /// The line `id` of project `project`'s tab, as the model holds it.
    pub(in crate::app::bom_tab) fn bom_edit_line(
        &self,
        project: ProjectId,
        id: &str,
    ) -> Option<StudioLine> {
        bom_edit_line(self, project, id)
    }

    /// The symbols of `line`, by the sheet they sit on: each designator's
    /// place, and the other units of the part on that sheet.
    fn bom_line_symbols(
        &self,
        project: ProjectId,
        line: &StudioLine,
    ) -> BTreeMap<PathBuf, BTreeSet<Uuid>> {
        bom_line_symbols(self, project, line)
    }

    /// Set `field` to `text` on every part of `line`, as one undo step across
    /// the sheets. `false`, with a Messages line, when nothing changed.
    pub(in crate::app::bom_tab) fn bom_write_line_field(
        &mut self,
        project: ProjectId,
        line: &StudioLine,
        field: EditField,
        text: &str,
    ) -> bool {
        bom_write_line_field(self, project, line, field, text)
    }

    /// The Enter of a cell: its text goes to every part of the line. A
    /// refusal leaves the cell open with what was typed.
    pub(super) fn bom_commit_cell(&mut self, project: ProjectId) -> Task<Message> {
        bom_commit_cell(self, project)
    }

    /// Add each `(line, row)` to its line's approved list as one step of the
    /// project's General history. `false`, with a Messages line, when nothing
    /// was added.
    pub(super) fn bom_add_approved(
        &mut self,
        project: ProjectId,
        adds: Vec<(String, String)>,
    ) -> bool {
        bom_add_approved(self, project, adds)
    }
}

fn bom_edit_line(app: &Signex, project: ProjectId, id: &str) -> Option<StudioLine> {
    app.document_view
        .bom_studio_tabs
        .get(&project)?
        .model()?
        .lines
        .iter()
        .find(|line| line.id == id)
        .cloned()
}

fn bom_line_symbols(
    app: &Signex,
    project: ProjectId,
    line: &StudioLine,
) -> BTreeMap<PathBuf, BTreeSet<Uuid>> {
    let mut by_sheet: BTreeMap<PathBuf, BTreeSet<Uuid>> = BTreeMap::new();
    let Some(built) = app
        .document_view
        .bom_studio_tabs
        .get(&project)
        .and_then(|tab| tab.built.as_ref())
    else {
        return by_sheet;
    };
    for designator in &line.designators {
        let Some(place) = built.places.get(designator) else {
            continue;
        };
        let symbols = by_sheet.entry(place.path.clone()).or_default();
        symbols.insert(place.symbol);
        if let Some(engine) = app.document_state.engines.get(&place.path) {
            let units = engine
                .document()
                .symbols
                .iter()
                .filter(|symbol| symbol.reference == *designator && !symbol.is_power);
            symbols.extend(units.map(|symbol| symbol.uuid));
        }
    }
    by_sheet
}

fn bom_write_line_field(
    app: &mut Signex,
    project: ProjectId,
    line: &StudioLine,
    field: EditField,
    text: &str,
) -> bool {
    // A part placed from a library row prices by that row, so a sheet MPN
    // that differs from the row's would show one part and price another.
    if field == EditField::Mpn && is_library_line(&line.id) {
        let why = t!(app.ui_state.i18n, ids::BOM_STUDIO_EDIT_MPN_FROM_LIBRARY);
        crate::diagnostics::log_warning(why.into_string());
        return false;
    }
    let parts = app.bom_line_symbols(project, line);
    if parts.is_empty() {
        let why = t!(app.ui_state.i18n, ids::BOM_STUDIO_EDIT_NO_PARTS);
        crate::diagnostics::log_warning(why.into_string());
        return false;
    }
    // A held sheet refuses the whole line before any sheet changes.
    for path in parts.keys() {
        if app.refuse_if_leased(path, EditKind::Edit).is_some() {
            return false;
        }
    }
    let count: usize = parts.values().map(BTreeSet::len).sum();
    let by_sheet: BTreeMap<PathBuf, Vec<Command>> = parts
        .into_iter()
        .map(|(path, symbols)| {
            let doc: Option<&SchematicSheet> = app
                .document_state
                .engines
                .get(&path)
                .map(|engine| engine.document());
            let commands = symbols
                .into_iter()
                .map(|symbol_id| Command::SetSymbolField {
                    symbol_id,
                    key: field_key(
                        doc.and_then(|d| d.symbols.iter().find(|s| s.uuid == symbol_id)),
                        field,
                    ),
                    value: text.to_string(),
                })
                .collect();
            (path, commands)
        })
        .collect();
    let sheets = by_sheet.len();
    if !app.apply_parameter_commands(by_sheet) {
        return false;
    }
    let name = match field {
        EditField::Mpn => ids::BOM_STUDIO_COL_MPN,
        EditField::Supplier => ids::BOM_STUDIO_COL_SUPPLIER,
    };
    let name = t!(app.ui_state.i18n, name).into_string();
    let done = t!(
        app.ui_state.i18n,
        ids::BOM_STUDIO_EDIT_DONE,
        "field" => name,
        "parts" => count,
        "sheets" => sheets
    );
    crate::diagnostics::log_info(done.into_string());
    true
}

fn bom_commit_cell(app: &mut Signex, project: ProjectId) -> Task<Message> {
    let Some(edit) = app
        .document_view
        .bom_studio_tabs
        .get(&project)
        .and_then(|tab| tab.edit.cell.clone())
    else {
        return Task::none();
    };
    let close = |app: &mut Signex| {
        if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&project) {
            tab.edit.cell = None;
        }
    };
    let Some(line) = app.bom_edit_line(project, &edit.line) else {
        close(app);
        return Task::none();
    };
    let text = edit.text.trim().to_string();
    let current = match edit.field {
        EditField::Mpn => line.mpn.clone(),
        EditField::Supplier => line.supplier.clone(),
    };
    if text == current.unwrap_or_default() {
        close(app);
        return Task::none();
    }
    if !app.bom_write_line_field(project, &line, edit.field, &text) {
        return Task::none();
    }
    close(app);
    if edit.field == EditField::Mpn
        && let Some(next) = line_id_after_mpn(&line, &text).filter(|next| *next != line.id)
    {
        if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&project) {
            tab.selected = Some(next.clone());
        }
        // The approved list (and the line's overage with it) follows the
        // MPN: a General step of its own, right after the sheet edit. A
        // line that changes kind takes only its overage along.
        if id_after_mpn(&line.id, &text).is_some() {
            app.bom_follow_mpn(project, &line.id, &next);
        } else {
            app.bom_follow_overage(project, &line.id, &next);
        }
    }
    app.request_bom_studio_build(project)
}

fn bom_add_approved(app: &mut Signex, project: ProjectId, adds: Vec<(String, String)>) -> bool {
    let (keyed, unkeyed): (Vec<_>, Vec<_>) = adds.into_iter().partition(|(line, _)| is_keyed(line));
    if !unkeyed.is_empty() {
        let why = t!(app.ui_state.i18n, ids::BOM_STUDIO_ADD_NO_KEY);
        crate::diagnostics::log_warning(why.into_string());
    }
    if keyed.is_empty() {
        return false;
    }
    match app.apply_bom_alternate(project, &ProjectBomCommand::AddAlternates { adds: keyed }) {
        Ok(changed) => changed,
        // The hold is in Messages already.
        Err(BomAlternateProblem::Held(_)) => false,
        Err(problem) => {
            let line = t!(
                app.ui_state.i18n,
                ids::BOM_STUDIO_ALTERNATES_REFUSED,
                "why" => problem.to_string()
            );
            crate::diagnostics::log_warning(line.into_string());
            false
        }
    }
}
