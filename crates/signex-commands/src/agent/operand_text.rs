//! An operand given as JSON, as the text the operand parser reads.

use serde_json::Value;

/// The text of an operand given as JSON: a string, a number, a boolean,
/// `[x, y]` for a point, a list of uuid strings for `ids`, or a list of
/// strings (`documents`, `part`, `query`) or of objects (the `edits` of
/// `apply_edits`) as compact JSON.
pub fn operand_text(name: &str, value: &Value) -> Result<String, String> {
    if name.contains('=') {
        return Err(format!("operand name `{name}` must not contain `=`"));
    }
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Bool(flag) => Ok(flag.to_string()),
        Value::Number(number) => Ok(number.to_string()),
        Value::Array(items) if name == "edits" && items.iter().all(Value::is_object) => {
            Ok(value.to_string())
        }
        // `documents`, the `part` / `query` lists of the library lookups
        // (#4089) and `revert`'s step ids (#4132) stay JSON: an item may
        // hold a comma (`4,7k`).
        Value::Array(items)
            if matches!(name, "documents" | "part" | "query" | "edits")
                && items.iter().all(Value::is_string) =>
        {
            Ok(value.to_string())
        }
        // The targets `ids` (#2326) as a JSON list reads as its comma form.
        Value::Array(items) if name == "ids" && items.iter().all(Value::is_string) => Ok(items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(",")),
        Value::Array(point) => match point.as_slice() {
            [Value::Number(x), Value::Number(y)] => Ok(format!("{x},{y}")),
            _ => Err(format!("operand `{name}` must be [x, y] when it is a list")),
        },
        // A document-to-revision object: `apply_edits`'s `expect_revisions`,
        // `restore_revisions`'s `revisions` (#3894) and `expect_revisions`
        // (#3931).
        Value::Object(map)
            if matches!(name, "expect_revisions" | "revisions")
                && map.values().all(Value::is_u64) =>
        {
            Ok(value.to_string())
        }
        Value::Null | Value::Object(_) => Err(format!(
            "operand `{name}` must be a string, number, boolean or [x, y]"
        )),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// `ids` as a JSON list of uuids is the comma text the targets parser
    /// reads; a list holding anything else keeps the point rule's reason.
    #[test]
    fn ids_as_a_list_of_strings_reads_as_comma_text() {
        let list = json!(["a", "b"]);
        assert_eq!(operand_text("ids", &list).unwrap(), "a,b");
        assert_eq!(operand_text("ids", &json!([])).unwrap(), "");
        assert!(operand_text("ids", &json!(["a", 1])).is_err());
        assert!(operand_text("summary", &list).is_err());
    }

    /// The library lookups' `part` and `query` lists arrive as JSON string
    /// lists and stay JSON text, so an item's comma is kept; a plain string
    /// is its own text, commas included.
    #[test]
    fn part_and_query_lists_of_strings_stay_json_text() {
        let list = json!(["R-1", "C-1"]);
        assert_eq!(operand_text("part", &list).unwrap(), r#"["R-1","C-1"]"#);
        assert_eq!(
            operand_text("query", &json!(["4,7k", "LM317"])).unwrap(),
            r#"["4,7k","LM317"]"#
        );
        assert_eq!(operand_text("part", &json!("4,7k")).unwrap(), "4,7k");
        assert!(operand_text("part", &json!(["R-1", 2])).is_err());
    }

    /// The list-of-objects form belongs to `edits` alone: any other operand
    /// keeps the old point rule, `[]` included.
    #[test]
    fn only_the_edits_operand_takes_a_list_of_objects() {
        let list = json!([{"id": "place_junction"}]);
        assert!(operand_text("edits", &list).is_ok());
        assert_eq!(operand_text("edits", &json!([])).unwrap(), "[]");
        for value in [json!([]), list] {
            let error = operand_text("at", &value).unwrap_err();
            assert_eq!(error, "operand `at` must be [x, y] when it is a list");
        }
    }
}
