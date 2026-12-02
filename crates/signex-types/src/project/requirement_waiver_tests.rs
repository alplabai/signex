//! A requirement's `waiver` in the `.snxprj` (#3066): read on every kind,
//! kept with its unknown keys and the list's unknown kinds on a round trip,
//! and the save writes `snxprj/1.2` only while a waiver is written.

use serde_json::{Value, json};

use super::*;

fn file_with(requirements: Value) -> String {
    json!({
        "name": "P", "dir": "", "schematic_root": null, "pcb_file": null,
        "requirements": requirements,
    })
    .to_string()
}

fn saved(path: &std::path::Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn a_waiver_reads_on_every_kind_and_a_blank_reason_waives_nothing() {
    let list = json!([
        {"id": "a", "kind": "erc_clean", "waiver": {"reason": "Known pin"}},
        {"id": "b", "kind": "layer_count", "max_layers": 4, "waiver": {"reason": " "}},
    ]);
    let entries: Vec<RequirementEntry> = serde_json::from_value(list).unwrap();
    let first = entries[0].requirement().expect("readable with a waiver");
    let waiver = first.waiver.as_ref().expect("waiver read");
    assert_eq!(waiver.reason, "Known pin");
    assert!(waiver.applies());
    let second = entries[1].requirement().expect("readable");
    assert!(!second.waiver.as_ref().unwrap().applies());
    assert!(entries.iter().all(RequirementEntry::has_waiver));
}

#[test]
fn a_waiver_that_is_no_object_is_kept_as_an_unreadable_entry() {
    let entry = RequirementEntry::read(json!({"id": "a", "kind": "erc_clean", "waiver": "yes"}));
    assert!(entry.requirement().is_none());
    assert!(entry.has_waiver(), "still written as 1.2");
}

#[test]
fn waivers_unknown_kinds_and_unknown_waiver_keys_round_trip_as_1_2() {
    let list = json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80,
         "waiver": {"reason": "Enclosure grew", "approved_by": "QA"}},
        {"id": "thermal", "kind": "thermal_budget", "max_c": 85},
        {"id": "erc", "kind": "erc_clean"},
    ]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    std::fs::write(&path, file_with(list.clone())).unwrap();
    let data = parse_project(&path).unwrap();
    assert!(data.requirements[0].requirement().is_some());
    assert!(data.requirements[1].requirement().is_none(), "unknown kind");
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_V1_2);
    write_project(&path, &data).unwrap();
    let first = std::fs::read(&path).unwrap();
    assert_eq!(saved(&path)["format"], json!(SNXPRJ_FORMAT_V1_2));
    assert_eq!(saved(&path)["requirements"], list);

    let back = parse_project(&path).unwrap();
    assert!(!back.is_from_newer_minor(), "this build reads 1.2");
    assert_eq!(back.requirements, data.requirements);
    write_project(&path, &back).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first, "byte-identical");
}

#[test]
fn the_token_rises_only_while_a_waiver_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    let list = json!([{"id": "erc", "kind": "erc_clean"}]);
    std::fs::write(&path, file_with(list)).unwrap();
    let mut data = parse_project(&path).unwrap();
    assert_eq!(
        snxprj_token(&data),
        SNXPRJ_FORMAT_V1,
        "a table alone stays 1"
    );

    data.set_requirement_field(0, RequirementField::Waiver, "Accepted")
        .unwrap();
    write_project(&path, &data).unwrap();
    assert_eq!(saved(&path)["format"], json!(SNXPRJ_FORMAT_V1_2));

    // Variant settings and a waiver: the higher token.
    data.add_variant("Lite").unwrap();
    data.set_default_variant(Some("Lite")).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_V1_2);

    data.set_requirement_field(0, RequirementField::Waiver, "")
        .unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_V1_1);
    data.set_default_variant(None).unwrap();
    write_project(&path, &data).unwrap();
    assert_eq!(saved(&path)["format"], json!(SNXPRJ_FORMAT_V1));
}

/// A build that stops at 1.1 opens a 1.2 project read-only and refuses its
/// saves, so it never drops the waiver.
#[test]
fn snxprj_1_2_opens_read_only_in_a_build_that_knows_only_1_1() {
    use crate::format_version::{FormatVersion, MissingToken, NewerMinor};
    let older = FormatVersion {
        current: SNXPRJ_FORMAT_V1_1,
        readable: &[SNXPRJ_FORMAT_V1, SNXPRJ_FORMAT_V1_1],
        newer_minor: NewerMinor::ReadOnly,
        missing: MissingToken::ReadAs(SNXPRJ_FORMAT_V1),
    };
    assert!(older.is_newer_minor(SNXPRJ_FORMAT_V1_2));
    assert!(older.refuse_save(SNXPRJ_FORMAT_V1_2).is_err());
    assert!(!snxprj_opens_read_only(SNXPRJ_FORMAT_V1_2));
}
