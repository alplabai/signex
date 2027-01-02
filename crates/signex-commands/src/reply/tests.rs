use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{describe, output_schema, typed_command_ids};
use crate::catalog::{all_metadata, metadata_for_str};

fn described(id: &str) -> Value {
    let command = metadata_for_str(id).expect("a catalog command");
    serde_json::to_value(describe(command)).expect("serialises")
}

fn names(object: &Value) -> BTreeSet<&str> {
    let object = object.as_object().expect("an object");
    object.keys().map(String::as_str).collect()
}

fn listed(array: &Value) -> BTreeSet<&str> {
    let array = array.as_array().expect("a list");
    array
        .iter()
        .map(|item| item.as_str().expect("text"))
        .collect()
}

#[test]
fn a_reply_type_answers_catalog_commands_and_no_command_has_two() {
    let mut seen = BTreeSet::new();
    for id in typed_command_ids() {
        assert!(metadata_for_str(id).is_some(), "`{id}` is no command");
        assert!(seen.insert(id), "`{id}` has two reply types");
    }
}

#[test]
fn describe_answers_for_every_command_and_says_whether_its_reply_has_a_schema() {
    let typed: BTreeSet<&str> = typed_command_ids().collect();
    for command in all_metadata() {
        let reply = described(command.id);
        assert_eq!(reply["protocol"], "signex-agent/1");
        assert_eq!(reply["id"], command.id);
        assert_eq!(reply["typed"], typed.contains(command.id), "{}", command.id);
        assert_eq!(
            reply["output_schema"].is_object(),
            typed.contains(command.id),
            "{}",
            command.id
        );
        let input = &reply["input_schema"];
        let operands: BTreeSet<&str> = command.operands.iter().map(|op| op.name).collect();
        assert_eq!(names(&input["properties"]), operands, "{}", command.id);
        let required = command.operands.iter().filter(|op| op.required);
        let required: BTreeSet<&str> = required.map(|op| op.name).collect();
        assert_eq!(listed(&input["required"]), required, "{}", command.id);
        assert_eq!(input["additionalProperties"], false);
    }
}

#[test]
fn the_input_schema_says_each_operand_s_text_and_json_forms() {
    let schema = described("set_footprint_position")["input_schema"].clone();
    let properties = &schema["properties"];
    assert_eq!(properties["document"]["type"], "string");
    assert_eq!(properties["at"]["type"], json!(["string", "array"]));
    assert_eq!(properties["ids"]["type"], json!(["string", "array"]));
    let ids = properties["ids"]["description"].as_str().expect("text");
    assert!(ids.contains("designators"), "{ids}");
}

/// A field that is always written is required, `null` or not.
#[test]
fn the_schema_of_list_documents_requires_every_key_of_a_document() {
    let schema = output_schema("list_documents").expect("typed");
    assert_eq!(
        listed(&schema["required"]),
        BTreeSet::from(["count", "documents"])
    );
    let row = &schema["$defs"]["ListedDocument"];
    assert_eq!(listed(&row["required"]), names(&row["properties"]));
    assert_eq!(row["properties"]["id"]["type"], json!(["string", "null"]));
}

/// The field is added beside the ones a document had, and `describe` says
/// that a `null` promises nothing.
#[test]
fn the_schema_of_list_documents_adds_why_a_save_is_refused() {
    let schema = output_schema("list_documents").expect("typed");
    let row = &schema["$defs"]["ListedDocument"];
    let keys = BTreeSet::from([
        "id",
        "kind",
        "path",
        "name",
        "project",
        "loaded",
        "dirty",
        "read_only",
        "saving",
        "open_in_window",
        "save_refused",
    ]);
    assert_eq!(names(&row["properties"]), keys);
    let said = row["properties"]["save_refused"]["description"].as_str();
    let said = said.expect("a description");
    assert!(said.contains("not a promise"), "{said}");
    let refused = &schema["$defs"]["SaveRefused"];
    let keys = BTreeSet::from(["cause", "reason"]);
    assert_eq!(listed(&refused["required"]), keys);
    assert_eq!(names(&refused["properties"]), keys);
}

/// #4426: a job edit names its fault only for a draft, so `fault` alone may
/// be left out; every Gerber setting is always written.
#[test]
fn the_schema_of_the_legend_clip_leaves_out_only_the_fault() {
    let schema = output_schema("set_job_gerber_legend_clip").expect("typed");
    assert_eq!(
        names(&schema["properties"]),
        BTreeSet::from(["job", "saved", "fault", "result"])
    );
    assert_eq!(
        listed(&schema["required"]),
        BTreeSet::from(["job", "saved", "result"])
    );
    let fault = &schema["properties"]["fault"]["type"];
    assert_eq!(fault, &json!(["string", "null"]));
    let settings = &schema["$defs"]["JobGerberSettings"];
    assert_eq!(
        listed(&settings["required"]),
        names(&settings["properties"])
    );
    let legend_clip = &settings["properties"]["legend_clip"]["type"];
    assert_eq!(legend_clip, &json!(["boolean", "null"]));
    let clearance = &settings["properties"]["legend_clearance_mm"]["type"];
    assert_eq!(clearance, &json!(["number", "null"]));
}

/// Each item past the board coordinate limit carries its full id beside
/// its label, the id `null` for the outline and the origin (#4227).
#[test]
fn the_schema_of_the_board_limit_reply_gives_each_item_an_id_and_a_label() {
    let schema = output_schema("project_set_board_coordinate_limit").expect("typed");
    let outside = &schema["$defs"]["BoardLimitOutside"];
    let items = outside["properties"]["items"]["items"]["$ref"].as_str();
    assert_eq!(items, Some("#/$defs/BoardLimitItem"));
    let item = &schema["$defs"]["BoardLimitItem"];
    assert_eq!(names(&item["properties"]), BTreeSet::from(["id", "label"]));
    assert_eq!(listed(&item["required"]), BTreeSet::from(["id", "label"]));
    assert_eq!(item["properties"]["id"]["type"], json!(["string", "null"]));
    assert_eq!(item["properties"]["label"]["type"], "string");
}

/// The serde attributes of the report hold in its schema: a field not in the
/// JSON is not in it, and one that may be left out is not required.
#[test]
fn the_schema_of_a_check_report_follows_its_serde_attributes() {
    let schema = output_schema("check_erc").expect("typed");
    let properties = names(&schema["properties"]);
    for hidden in ["cautions", "gaps", "requirement_notes", "made_runs"] {
        assert!(!properties.contains(hidden), "{hidden}");
    }
    let optional = BTreeSet::from(["baseline", "passed", "rule_set", "verdicts"]);
    let required = listed(&schema["required"]);
    let left: BTreeSet<&str> = properties.difference(&required).copied().collect();
    assert_eq!(left, optional);
    assert_eq!(output_schema("check_drc"), Some(schema.clone()));
}
