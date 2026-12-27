//! The text form of the operands that hold a list or a map: the edit list of
//! `apply_edits` (#2178), the revisions and the documents.

use serde_json::{Map, Value, json};

use super::operand_text;

/// The most edits one call may carry: the app runs them all before the
/// person's next keystroke is handled.
pub const MAX_EDITS: usize = 256;

/// One edit of the list: a command id and its operands as the text
/// `CommandArgs::parse_operands` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditSpec {
    pub id: String,
    pub operands: Vec<(String, String)>,
}

/// `{"<document>": revision, ..}`, the revision each other sheet of a
/// cross-sheet `apply_edits` call must be at, in document order of the text.
pub fn parse_expect_revisions(text: &str) -> Result<Vec<(String, u64)>, String> {
    parse_revision_map("expect_revisions", text)
}

/// `{"<document>": revision, ..}`, the documents `restore_revisions` puts
/// back and the revision each goes back to (#3894).
pub fn parse_revisions(text: &str) -> Result<Vec<(String, u64)>, String> {
    parse_revision_map("revisions", text)
}

/// The JSON object of document to revision number the operand `operand`
/// holds.
fn parse_revision_map(operand: &str, text: &str) -> Result<Vec<(String, u64)>, String> {
    let shape = || format!("`{operand}` must be a JSON object of document to revision number");
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(text) else {
        return Err(shape());
    };
    map.iter()
        .map(|(document, revision)| Ok((document.clone(), revision.as_u64().ok_or_else(shape)?)))
        .collect()
}

/// `["<document>", ..]`, the sheets of a cross-sheet group a `revert` names.
pub fn parse_documents(text: &str) -> Result<Vec<String>, String> {
    const SHAPE: &str = "`documents` must be a JSON list of document ids or paths";
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(text) else {
        return Err(SHAPE.to_string());
    };
    items
        .iter()
        .map(|item| item.as_str().map(str::to_string).ok_or(SHAPE.to_string()))
        .collect()
}

/// `[{"id": "..", "args": {..}}, ..]` as edits. Nothing else is read: an
/// unknown key, a missing id or a list over [`MAX_EDITS`] is refused with the
/// position of the edit.
pub fn parse_edit_list(text: &str) -> Result<Vec<EditSpec>, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| format!("`edits` is not JSON: {error}"))?;
    let Value::Array(items) = value else {
        return Err("`edits` must be a JSON list of {\"id\", \"args\"} objects".to_string());
    };
    if items.len() > MAX_EDITS {
        return Err(format!(
            "`edits` has {} entries; one call takes at most {MAX_EDITS}",
            items.len()
        ));
    }
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            parse_edit(item).map_err(|reason| format!("edit {}: {reason}", index + 1))
        })
        .collect()
}

fn parse_edit(item: &Value) -> Result<EditSpec, String> {
    let Value::Object(object) = item else {
        return Err("must be an object {\"id\", \"args\"}".to_string());
    };
    if let Some(key) = object
        .keys()
        .find(|key| !matches!(key.as_str(), "id" | "args"))
    {
        return Err(format!("has an unknown key `{key}`"));
    }
    let Some(Value::String(id)) = object.get("id") else {
        return Err("needs a string `id`".to_string());
    };
    let args = match object.get("args") {
        None => &Map::new(),
        Some(Value::Object(args)) => args,
        Some(_) => return Err("`args` must be an object".to_string()),
    };
    let operands = args
        .iter()
        .map(|(name, value)| Ok((name.clone(), operand_text(name, value)?)))
        .collect::<Result<_, String>>()?;
    Ok(EditSpec {
        id: id.clone(),
        operands,
    })
}

/// The list as the text [`parse_edit_list`] reads back, every operand in its
/// text form.
pub fn edit_list_text(edits: &[EditSpec]) -> String {
    let items: Vec<Value> = edits
        .iter()
        .map(|edit| {
            let args: Map<String, Value> = edit
                .operands
                .iter()
                .map(|(name, text)| (name.clone(), json!(text)))
                .collect();
            json!({"id": edit.id, "args": args})
        })
        .collect();
    Value::Array(items).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The revisions of a cross-sheet call are an object of whole numbers, and
    /// only the `expect_revisions` operand takes one.
    #[test]
    fn expect_revisions_is_an_object_of_whole_numbers_and_only_there() {
        let map = json!({"b.snxsch": 12});
        assert_eq!(
            operand_text("expect_revisions", &map).unwrap(),
            r#"{"b.snxsch":12}"#
        );
        assert!(operand_text("expect_revisions", &json!({"b": "x"})).is_err());
        assert!(operand_text("summary", &map).is_err());
        assert_eq!(
            parse_expect_revisions(r#"{"b.snxsch":12}"#).unwrap(),
            [("b.snxsch".to_string(), 12)]
        );
        assert!(parse_expect_revisions("[1]").is_err());
        assert!(parse_expect_revisions(r#"{"b":-1}"#).is_err());
    }

    /// #3894: the documents a restore puts back are the same object of whole
    /// numbers, under `revisions`, and a refusal names that operand.
    #[test]
    fn revisions_is_an_object_of_whole_numbers() {
        let map = json!({"a.snxsch": 790});
        assert_eq!(
            operand_text("revisions", &map).unwrap(),
            r#"{"a.snxsch":790}"#
        );
        assert_eq!(
            parse_revisions(r#"{"a.snxsch":790}"#).unwrap(),
            [("a.snxsch".to_string(), 790)]
        );
        let refused = parse_revisions(r#"{"a":"x"}"#).unwrap_err();
        assert!(refused.contains("`revisions`"), "{refused}");
    }

    /// The sheets a `revert` names are a list of strings, and only the
    /// `documents` operand takes one.
    #[test]
    fn documents_is_a_list_of_strings_and_only_there() {
        let list = json!(["a.snxsch", "b.snxsch"]);
        assert_eq!(
            operand_text("documents", &list).unwrap(),
            r#"["a.snxsch","b.snxsch"]"#
        );
        assert!(operand_text("documents", &json!([1, 2, 3])).is_err());
        assert!(operand_text("summary", &list).is_err());
        assert_eq!(
            parse_documents(r#"["a","b"]"#).unwrap(),
            ["a".to_string(), "b".to_string()]
        );
        assert!(parse_documents(r#"["a",1]"#).is_err());
        assert!(parse_documents("{}").is_err());
    }

    #[test]
    fn a_list_round_trips_with_every_operand_as_text() {
        let list = r##"[{"id":"place_junction","args":{"at":[5.08,0]}},{"id":"color_net","args":{"color":"#336699","at":"5,0"}},{"id":"clear_all_net_colors"}]"##;
        let edits = parse_edit_list(list).unwrap();
        assert_eq!(edits[0].operands, [("at".into(), "5.08,0".into())]);
        assert_eq!(edits[2].operands, []);
        assert_eq!(parse_edit_list(&edit_list_text(&edits)).unwrap(), edits);
    }

    #[test]
    fn a_malformed_list_is_refused_with_the_position() {
        for (list, needle) in [
            ("{}", "must be a JSON list"),
            ("[1]", "edit 1: must be an object"),
            (
                r#"[{"id":"x","extra":1}]"#,
                "edit 1: has an unknown key `extra`",
            ),
            (r#"[{"args":{}}]"#, "edit 1: needs a string `id`"),
            (
                r#"[{"id":"a"},{"id":"b","args":[]}]"#,
                "edit 2: `args` must be an object",
            ),
            (
                r#"[{"id":"a","args":{"at":null}}]"#,
                "must be a string, number",
            ),
            ("nope", "is not JSON"),
        ] {
            let error = parse_edit_list(list).unwrap_err();
            assert!(error.contains(needle), "{list}: {error}");
        }
        let long = format!("[{}]", vec![r#"{"id":"a"}"#; MAX_EDITS + 1].join(","));
        assert!(parse_edit_list(&long).unwrap_err().contains("at most"));
    }
}
