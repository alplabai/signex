//! `find_similar_items document= id= [fields=]` (#2403, #3156): the objects
//! of one board or schematic sheet that agree with the object `id` on each
//! property `fields` lists (`kind` when left out), as the Find Similar
//! dialog selects them. The properties and the matching are the dialog's
//! (`signex_engine::find_similar`); `fields` is its Same choices and every
//! other property is Any. The board half is in `board_nets`. Shapes:
//! `docs/CLI.md`, "Board queries".

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::{
    SimilarValue, criteria_for_fields, describe, find_similar, item_by_id, properties_of,
};

use super::board_nets::find_similar_on_board;
use super::{CallContext, DocumentState, OperandValues, QueryAnswer, text};
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentKind;

/// The criteria as the answer lists them: each property and the seed's value.
pub(super) fn criteria_json(criteria: &[SimilarValue]) -> Vec<Value> {
    criteria
        .iter()
        .map(|c| json!({ "property": c.property.key(), "value": c.value }))
        .collect()
}

/// `find_similar_items`: on a schematic sheet, or on a board.
pub(super) fn find_similar_items(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let entry = docs.document_operand(call, operands)?;
    match &entry.key {
        Some(DocumentKey::Schematic(path)) => {
            find_similar_on_sheet(docs, path, &entry.name, operands)
        }
        None if matches!(entry.kind, DocumentKind::Schematic) => {
            Err(format!("{} is not loaded", entry.name).into())
        }
        _ => find_similar_on_board(docs, call, operands),
    }
}

/// The sheet half: the objects of the sheet at `path` that agree with
/// the one whose uuid is `id`.
fn find_similar_on_sheet(
    docs: &DocumentState,
    path: &Path,
    name: &str,
    operands: &OperandValues,
) -> QueryAnswer {
    let sheet = docs
        .engines
        .get(path)
        .ok_or("the sheet is not loaded")?
        .document();
    let given = text(operands, "id").unwrap_or_default().trim();
    let id = uuid::Uuid::parse_str(given)
        .map_err(|_| format!("`{given}` is not an id (a hyphenated uuid)"))?;
    let seed =
        item_by_id(sheet, id).ok_or_else(|| format!("nothing on the sheet has the id {id}"))?;
    let values = properties_of(sheet, &seed);
    let criteria = criteria_for_fields(&values, text(operands, "fields"))?;
    let items = find_similar(sheet, &criteria);
    Ok(json!({
        "document": name,
        "kind": "schematic",
        "seed": describe(sheet, &seed),
        "criteria": criteria_json(&criteria),
        "count": items.len(),
        "ids": items.iter().map(|i| i.uuid.to_string()).collect::<Vec<_>>(),
    })
    .into())
}
