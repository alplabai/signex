//! `query_library part=<placed part id>`: the id of a part placed on the
//! call's sheet (`document`, else the active sheet) names the library row
//! the part was placed from, as `change_component` reads it
//! (`library_id` and `row_id` on the placed symbol). A `document` naming a
//! project looks on its loaded sheets, the active one first.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::part_operands::library_row;
use crate::app::command::{CommandArgs, OperandValue};
use crate::app::document::DocumentKey;
use crate::library::state::OpenLibrary;

/// Said after the plain refusal when the part id may be a placed part's but
/// `document` names no loaded sheet that has it.
pub(super) const NAME_THE_SHEET: &str = "a placed part's id is read from a loaded sheet: name \
     that sheet, or its project with the sheet loaded, in `document`";

/// What a `part` that is no row id or part number reads as.
pub(super) enum Placed {
    /// Not a placed part of the sheets looked on: the plain refusal stands.
    NotPlaced,
    /// A uuid, but `document` names no loaded sheet, or a project none of
    /// whose loaded sheets has it: the plain refusal adds [`NAME_THE_SHEET`].
    NoSheet,
    /// The row the placed part came from with `resolved_from`, or why it
    /// names no row here.
    Row(Result<((String, Uuid), Value), String>),
}

/// The row and the `resolved_from` object, when `part` is the id of a part
/// placed on the call's sheets.
pub(super) fn placed_part_row(
    app: &Signex,
    args: &CommandArgs,
    library: &OpenLibrary,
    part: &str,
) -> Placed {
    let Ok(id) = Uuid::parse_str(part.trim()) else {
        return Placed::NotPlaced;
    };
    let Some((sheets, named_project)) = call_sheets(app, args) else {
        return Placed::NoSheet;
    };
    let engines = &app.document_state.engines;
    let found = sheets.iter().find_map(|sheet| {
        let doc = engines.get(sheet)?.document();
        let symbol = doc.symbols.iter().find(|s| s.uuid == id)?;
        Some((sheet, symbol))
    });
    let Some((sheet, symbol)) = found else {
        return if named_project {
            Placed::NoSheet
        } else {
            Placed::NotPlaced
        };
    };
    let designator = (!symbol.reference.is_empty()).then(|| symbol.reference.clone());
    let name = designator.clone().unwrap_or_else(|| id.to_string());
    let document = app
        .held_document_id(&DocumentKey::Schematic(sheet.clone()))
        .map(|doc_id| doc_id.to_string());
    let from = json!({
        "symbol": id.to_string(),
        "designator": designator,
        "document": document,
    });
    let row = row_of_placed(library, &name, symbol.library_id, symbol.row_id);
    Placed::Row(row.map(|row| (row, from)))
}

/// The sheets to look on, and whether `document` named a project: the sheet
/// `document` names, the loaded sheets of the project it names, else the
/// active sheet. `None` when `document` names neither a loaded sheet nor an
/// open project.
fn call_sheets(app: &Signex, args: &CommandArgs) -> Option<(Vec<PathBuf>, bool)> {
    let target = match args.operand("document") {
        None => {
            let active = app.document_state.active_path.iter().cloned().collect();
            return Some((active, false));
        }
        Some(OperandValue::Document(target)) => target,
        Some(_) => return None,
    };
    let entry = app.resolve_document_target(target).ok()?;
    match entry.key {
        Some(DocumentKey::Schematic(path)) => Some((vec![path], false)),
        Some(DocumentKey::Project(_)) => {
            let project = app.project_named(target).ok()?;
            Some((project_sheets(app, &project.path), true))
        }
        _ => None,
    }
}

/// The loaded sheets of the project at `project`, the active one first, the
/// rest in path order.
fn project_sheets(app: &Signex, project: &Path) -> Vec<PathBuf> {
    let docs = &app.document_state;
    let mut sheets: Vec<PathBuf> = docs
        .engines
        .keys()
        .filter(|path| {
            docs.document_project(path.as_path())
                .is_some_and(|owner| owner.path.as_path() == project)
        })
        .cloned()
        .collect();
    sheets.sort_unstable();
    let active = docs.active_path.as_ref();
    if let Some(at) = active.and_then(|active| sheets.iter().position(|p| p == active)) {
        let first = sheets.remove(at);
        sheets.insert(0, first);
    }
    sheets
}

/// The row of `library` a placed part `name` came from.
fn row_of_placed(
    library: &OpenLibrary,
    name: &str,
    library_id: Option<Uuid>,
    row_id: Option<Uuid>,
) -> Result<(String, Uuid), String> {
    let Some(row_id) = row_id else {
        return Err(format!(
            "placed part {name} was not placed from a library row"
        ));
    };
    if let Some(other) = library_id.filter(|other| *other != library.library_id) {
        return Err(format!(
            "placed part {name} comes from library {other}, not {}; name that library",
            library.display_name
        ));
    }
    library_row(library, &row_id.to_string()).map_err(|_| {
        format!(
            "placed part {name} names row {row_id}, which library {} does not have",
            library.display_name
        )
    })
}
