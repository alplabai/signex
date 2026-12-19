//! `query_library part=<placed part id>`: the id of a part placed on the
//! call's sheet (`document`, else the active sheet) names the library row
//! the part was placed from, as `change_component` reads it
//! (`library_id` and `row_id` on the placed symbol).

use std::path::PathBuf;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::command::document_operands::named;
use crate::app::command::part_operands::library_row;
use crate::app::document::DocumentKey;
use crate::library::state::OpenLibrary;

/// The row and the `resolved_from` object, when `part` is the id of a part
/// placed on the call's sheet; `None` when it is not, so the caller keeps its
/// own refusal. `Some(Err)` says why the placed part names no row here.
pub(super) fn placed_part_row(
    app: &Signex,
    args: &CommandArgs,
    library: &OpenLibrary,
    part: &str,
) -> Option<Result<((String, Uuid), Value), String>> {
    let id = Uuid::parse_str(part.trim()).ok()?;
    let sheet = call_sheet(app, args)?;
    let doc = app.document_state.engines.get(&sheet)?.document();
    let symbol = doc.symbols.iter().find(|s| s.uuid == id)?;
    let designator = (!symbol.reference.is_empty()).then(|| symbol.reference.clone());
    let name = designator.clone().unwrap_or_else(|| id.to_string());
    let document = app
        .held_document_id(&DocumentKey::Schematic(sheet))
        .map(|doc_id| doc_id.to_string());
    let from = json!({
        "symbol": id.to_string(),
        "designator": designator,
        "document": document,
    });
    let row = row_of_placed(library, &name, symbol.library_id, symbol.row_id);
    Some(row.map(|row| (row, from)))
}

/// The sheet `document` names, else the active one; `None` for a call
/// naming no loaded sheet.
fn call_sheet(app: &Signex, args: &CommandArgs) -> Option<PathBuf> {
    if args.operand("document").is_none() {
        return app.document_state.active_path.clone();
    }
    match named(app, args).ok()?.key {
        Some(DocumentKey::Schematic(path)) => Some(path),
        _ => None,
    }
}

/// The row of `library` a placed part `name` came from.
fn row_of_placed(
    library: &OpenLibrary,
    name: &str,
    library_id: Option<Uuid>,
    row_id: Option<Uuid>,
) -> Result<(String, Uuid), String> {
    let Some(row_id) = row_id else {
        return Err(format!("placed part {name} was not placed from a library row"));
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
