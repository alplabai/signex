//! A Parameter Manager column rename (#4070): each listed part's value and
//! shown text move to the new name in one undo step
//! (`Command::RenameSymbolField`). A rename is refused, with nothing
//! changed, while something else still names the parameter: a variant's
//! override, a field expression, the open BOM's column set. A part that
//! already has the new name, or is locked, keeps the old one and is named.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_engine::Command;
use signex_i18n::{ids, t};
use signex_output::BomColumn;
use signex_types::part_fields::{expression_names_field, expressions_name_field};
use uuid::Uuid;

use crate::app::Signex;

/// What still names the parameter `from`, as Messages lists it; empty when
/// nothing does.
fn rename_blockers(app: &Signex, from: &str) -> Vec<String> {
    let i18n = &app.ui_state.i18n;
    let mut uses = Vec::new();
    let overrides = (app.document_state.projects.iter())
        .flat_map(|project| project.data.variant_settings.parts.iter())
        .filter(|entry| entry.parameters.contains_key(from));
    for entry in overrides {
        let part = entry.designator.clone();
        let variant = entry.variant.clone();
        let line = t!(i18n, ids::DIALOG_PARAMETER_MANAGER_RENAME_USE_VARIANT,
            "part" => part, "variant" => variant);
        uses.push(line.into_string());
    }
    uses.extend(expression_uses(app, from));
    let named = |column: &BomColumn| matches!(column, BomColumn::Custom(name) if name == from);
    if let Some(bom) = &app.document_view.bom_preview
        && (bom.options.columns.iter().any(named)
            || bom.column_set.template_columns.iter().any(named))
    {
        uses.push(t!(i18n, ids::DIALOG_PARAMETER_MANAGER_RENAME_USE_BOM).into_string());
    }
    uses
}

/// The `=` expressions that name `from`, on every open sheet and every
/// listed one (a closed sheet All sheets read): a part's fields and a text
/// note's text, which evaluates as a field does.
fn expression_uses(app: &Signex, from: &str) -> Vec<String> {
    let i18n = &app.ui_state.i18n;
    let mut sheets: BTreeMap<PathBuf, &signex_types::schematic::SchematicSheet> =
        (app.document_state.engines.iter())
            .map(|(path, engine)| (path.clone(), engine.document()))
            .collect();
    for listed in app.parameter_documents() {
        sheets
            .entry(listed.path.to_path_buf())
            .or_insert(listed.doc);
    }
    let mut uses = Vec::new();
    for (path, sheet) in &sheets {
        for symbol in (sheet.symbols.iter()).filter(|s| expressions_name_field(s, from)) {
            let part = symbol.reference.clone();
            let line =
                t!(i18n, ids::DIALOG_PARAMETER_MANAGER_RENAME_USE_EXPRESSION, "part" => part);
            uses.push(line.into_string());
        }
        if (sheet.text_notes.iter()).any(|note| expression_names_field(&note.text, from)) {
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            let line = t!(i18n, ids::DIALOG_PARAMETER_MANAGER_RENAME_USE_NOTE, "sheet" => name);
            uses.push(line.into_string());
        }
    }
    uses
}

/// The rename commands by sheet, the parts they rename (sheet, symbol) and
/// the designators of those left as they are.
type RenamePlan = (
    BTreeMap<PathBuf, Vec<Command>>,
    Vec<(PathBuf, Uuid)>,
    Vec<String>,
);

fn rename_plan(app: &Signex, from: &str, to: &str) -> RenamePlan {
    let (mut by_sheet, mut renamed, mut kept) = (BTreeMap::new(), Vec::new(), Vec::new());
    for sheet in app.parameter_documents() {
        let mut commands = Vec::new();
        let parts =
            (sheet.doc.symbols.iter()).filter(|s| !s.is_power && s.fields.contains_key(from));
        for symbol in parts {
            if symbol.locked || symbol.fields.contains_key(to) {
                kept.push(symbol.reference.clone());
                continue;
            }
            renamed.push((sheet.path.to_path_buf(), symbol.uuid));
            commands.push(Command::RenameSymbolField {
                symbol_id: symbol.uuid,
                from: from.to_string(),
                to: to.to_string(),
            });
        }
        by_sheet.insert(sheet.path.to_path_buf(), commands);
    }
    (by_sheet, renamed, kept)
}

/// Rename the column `from` to `to`; refused with a Messages line while
/// something else still names `from`.
pub(super) fn rename_parameter(app: &mut Signex, from: &str, to: &str) {
    let to = to.trim();
    if to.is_empty() || to == from || signex_engine::is_reserved_symbol_key(to) {
        return;
    }
    let uses = rename_blockers(app, from);
    if !uses.is_empty() {
        let line = t!(app.ui_state.i18n, ids::DIALOG_PARAMETER_MANAGER_RENAME_REFUSED,
            "from" => from.to_string(), "to" => to.to_string(), "uses" => uses.join(", "));
        crate::diagnostics::log_warning(line.into_string());
        return;
    }
    let (by_sheet, renamed, kept) = rename_plan(app, from, to);
    if !kept.is_empty() {
        let line = t!(app.ui_state.i18n, ids::DIALOG_PARAMETER_MANAGER_RENAME_SKIPPED,
            "parts" => kept.join(", "), "from" => from.to_string(), "to" => to.to_string());
        crate::diagnostics::log_warning(line.into_string());
    }
    if app.apply_parameter_commands(by_sheet) {
        let table = &mut app.ui_state.parameter_table;
        table.session.rename_key(&renamed, from, to);
        table.new_key.clear();
        table.hovered_column = None;
    }
}

#[cfg(test)]
#[path = "parameter_rename_tests.rs"]
mod tests;
