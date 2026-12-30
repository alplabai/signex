//! The JSON schema of a command's operands, from its catalog row.

use schemars::consts::meta_schemas::DRAFT2020_12;
use serde_json::{Map, Value, json};

use crate::catalog::{
    CommandMetadata, MAX_TARGETS, Operand, OperandKind, ids_take_designators, ids_take_item_refs,
    ids_take_part_texts,
};

/// The schema of `command`'s operands: an object with one property per
/// operand. Each takes the text `signex-cli` sends, and the JSON value
/// [`crate::agent::operand_text`] reads as that text.
pub(super) fn input_schema(command: &CommandMetadata) -> Value {
    let properties: Map<String, Value> = command
        .operands
        .iter()
        .map(|operand| {
            (
                operand.name.to_string(),
                operand_schema(command.id, operand),
            )
        })
        .collect();
    let required: Vec<&str> = command
        .operands
        .iter()
        .filter(|operand| operand.required)
        .map(|operand| operand.name)
        .collect();
    json!({
        "$schema": DRAFT2020_12,
        "title": command.id,
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

fn operand_schema(command: &str, operand: &Operand) -> Value {
    match operand.kind {
        OperandKind::Point => json!({
            "description": "`x,y` in mm, or `designator.pin`; as JSON also [x, y]",
            "type": ["string", "array"],
            "items": {"type": "number"},
            "minItems": 2,
            "maxItems": 2,
        }),
        OperandKind::Angle => json!({
            "description": "a multiple of 90 degrees within ±360",
            "type": ["string", "number"],
        }),
        OperandKind::Turn => json!({
            "description": "degrees within ±360",
            "type": ["string", "number"],
        }),
        OperandKind::Length => json!({
            "description": "a length in mm, above zero",
            "type": ["string", "number"],
        }),
        OperandKind::Text => json!({
            "description": "text; a number or a boolean is read as its text",
            "type": ["string", "number", "boolean"],
        }),
        OperandKind::Path => json!({
            "description": "an absolute path on the host running the command",
            "type": "string",
        }),
        OperandKind::Bool => json!({
            "description": "true or false",
            "enum": [true, false, "true", "false"],
        }),
        OperandKind::Color => json!({
            "description": "an opaque colour, `#rrggbb`",
            "type": "string",
        }),
        OperandKind::Document => json!({
            "description": "a document: its id (a hyphenated uuid) or an absolute path",
            "type": "string",
        }),
        OperandKind::Targets => json!({
            "description": targets_text(command),
            "type": ["string", "array"],
            "items": {"type": "string"},
            "minItems": 1,
            "maxItems": MAX_TARGETS,
        }),
    }
}

/// What the parts of a targets list of `command` name.
fn targets_text(command: &str) -> &'static str {
    if ids_take_item_refs(command) {
        "uuids, designators or pad references (`J1.A6`), comma separated; as JSON also a list"
    } else if ids_take_designators(command) {
        "uuids or designators, comma separated; as JSON also a list"
    } else if ids_take_part_texts(command) {
        "uuids, or a text of a part as `<part uuid>/designator`, `/value` or `/<parameter>`, \
         comma separated; as JSON also a list"
    } else {
        "uuids, comma separated; as JSON also a list"
    }
}
