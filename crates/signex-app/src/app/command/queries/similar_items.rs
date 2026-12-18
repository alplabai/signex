//! `find_similar_items document= id= [fields=]` (#2403, #3156): the objects
//! of one board or schematic sheet that agree with the object `id` on each
//! property `fields` lists (`kind` when left out), as the Find Similar
//! dialog selects them. The properties and the matching are the dialog's
//! (`signex_engine::find_similar`); `fields` is its Same choices and every
//! other property is Any. The board half is in `board`. Shapes:
//! `docs/CLI.md`, "Board queries".

use serde_json::{Value, json};
use signex_engine::{
    SimilarValue, criteria_for_fields, describe, find_similar, item_by_id, properties_of,
};

use super::{Answer, text_operand};
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentKind;

/// The criteria as the answer lists them: each property and the seed's value.
pub(super) fn criteria_json(criteria: &[SimilarValue]) -> Vec<Value> {
    criteria
        .iter()
        .map(|c| json!({ "property": c.property.key(), "value": c.value }))
        .collect()
}

impl Signex {
    /// `find_similar_items`: on a schematic sheet, or on a board.
    pub(super) fn find_similar_items(&self, args: &CommandArgs) -> Answer {
        find_similar_items(self, args)
    }

    /// The sheet half: the objects of the sheet at `path` that agree with
    /// the one whose uuid is `id`.
    fn find_similar_on_sheet(
        &self,
        path: &std::path::Path,
        name: &str,
        args: &CommandArgs,
    ) -> Answer {
        find_similar_on_sheet(self, path, name, args)
    }
}

fn find_similar_items(app: &Signex, args: &CommandArgs) -> Answer {
    let entry = app.document_operand(args)?;
    match &entry.key {
        Some(DocumentKey::Schematic(path)) => app.find_similar_on_sheet(path, &entry.name, args),
        None if matches!(entry.kind, DocumentKind::Schematic) => {
            Err(format!("{} is not loaded", entry.name))
        }
        _ => app.find_similar_on_board(args),
    }
}

fn find_similar_on_sheet(
    app: &Signex,
    path: &std::path::Path,
    name: &str,
    args: &CommandArgs,
) -> Answer {
    let sheet = app
        .document_state
        .engines
        .get(path)
        .ok_or("the sheet is not loaded")?
        .document();
    let text = text_operand(args, "id").unwrap_or_default().trim();
    let id = uuid::Uuid::parse_str(text)
        .map_err(|_| format!("`{text}` is not an id (a hyphenated uuid)"))?;
    let seed =
        item_by_id(sheet, id).ok_or_else(|| format!("nothing on the sheet has the id {id}"))?;
    let values = properties_of(sheet, &seed);
    let criteria = criteria_for_fields(&values, text_operand(args, "fields"))?;
    let items = find_similar(sheet, &criteria);
    Ok(json!({
        "document": name,
        "kind": "schematic",
        "seed": describe(sheet, &seed),
        "criteria": criteria_json(&criteria),
        "count": items.len(),
        "ids": items.iter().map(|i| i.uuid.to_string()).collect::<Vec<_>>(),
    }))
}
