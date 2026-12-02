//! #3074: the `extensions` object of a `.snxprj` keeps each extension's
//! value byte for byte, installed or not, and changes no format token.

use super::*;
use serde_json::json;

/// One extension's value written the way no serializer writes it: unsorted
/// keys, a trailing zero, an exponent, inner spaces and a big integer.
const OPAQUE: &str = r#"{"z": 1.50, "a": [1e2, "x", null], "big": 123456789012345678901234567890}"#;

fn project_text(extensions: &str) -> String {
    format!(
        r#"{{"format":"{SNXPRJ_FORMAT_V1}","name":"P","dir":"","schematic_root":null,"pcb_file":null,
           "extensions": {extensions}}}"#
    )
}

fn load(text: &str) -> ProjectData {
    parse_project_bytes(Path::new("/p/P.snxprj"), text.as_bytes(), |_| false).expect("a project")
}

fn saved(data: &ProjectData) -> String {
    String::from_utf8(encode_project(data).expect("encodes")).expect("utf-8")
}

fn blank() -> ProjectData {
    load(&format!(
        r#"{{"format":"{SNXPRJ_FORMAT_V1}","name":"P","dir":"","schematic_root":null,"pcb_file":null}}"#
    ))
}

#[test]
fn an_extension_value_survives_a_load_and_save_byte_for_byte() {
    let data = load(&project_text(&format!(r#"{{"other": {OPAQUE}}}"#)));
    assert_eq!(
        data.extensions.raw("other").map(|raw| raw.get()),
        Some(OPAQUE)
    );
    let text = saved(&data);
    assert!(
        text.contains(&format!(r#""other": {OPAQUE}"#)),
        "the value was rewritten:\n{text}"
    );
    // A second load and save is a fixed point.
    assert_eq!(saved(&load(&text)), text);
}

#[test]
fn one_extension_storing_a_value_leaves_another_s_untouched() {
    let mut data = load(&project_text(&format!(r#"{{"other": {OPAQUE}}}"#)));
    let changed = data
        .set_extension_data("sample", Some(&json!({"steps": 2})))
        .unwrap();
    assert!(changed);
    let text = saved(&data);
    assert!(text.contains(&format!(r#""other": {OPAQUE}"#)), "{text}");
    let again = load(&text);
    assert_eq!(again.extensions.value("sample"), Some(json!({"steps": 2})));
    assert_eq!(
        again.extensions.names().collect::<Vec<_>>(),
        ["other", "sample"]
    );
}

#[test]
fn storing_the_same_value_again_is_no_change_and_none_drops_it() {
    let mut data = blank();
    assert!(data.set_extension_data("sample", Some(&json!(1))).unwrap());
    assert!(!data.set_extension_data("sample", Some(&json!(1))).unwrap());
    assert!(data.set_extension_data("sample", None).unwrap());
    assert!(!data.set_extension_data("sample", None).unwrap());
    assert!(
        !saved(&data).contains(EXTENSIONS_KEY),
        "an empty object is skipped"
    );
}

#[test]
fn no_extension_data_writes_no_key_and_keeps_the_format_token() {
    let data = blank();
    let text = saved(&data);
    assert!(!text.contains(EXTENSIONS_KEY));
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["format"], json!(SNXPRJ_FORMAT_V1));
}

#[test]
fn extension_data_changes_no_format_token_either() {
    let mut data = blank();
    data.set_extension_data("sample", Some(&json!("x")))
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&saved(&data)).unwrap();
    assert_eq!(
        value["format"],
        json!(SNXPRJ_FORMAT_V1),
        "an older build keeps it as an unknown key"
    );
    assert_eq!(value[EXTENSIONS_KEY]["sample"], json!("x"));
}

#[test]
fn the_object_sits_at_its_sorted_place_among_the_keys() {
    let mut data = blank();
    data.set_extension_data("sample", Some(&json!(1))).unwrap();
    let text = saved(&data);
    let at = |key: &str| text.find(&format!("\"{key}\"")).unwrap();
    assert!(at("dir") < at(EXTENSIONS_KEY));
    assert!(at(EXTENSIONS_KEY) < at("format"));
    serde_json::from_str::<serde_json::Value>(&text).expect("valid JSON");
}

#[test]
fn an_unreadable_entry_is_kept_as_read_and_refuses_a_store() {
    let mut data = load(&project_text("[1, 2]"));
    assert!(data.has_unreadable_extension_data());
    assert!(matches!(
        data.set_extension_data("sample", Some(&json!(1))),
        Err(ExtensionDataError::Unreadable)
    ));
    let value: serde_json::Value = serde_json::from_str(&saved(&data)).unwrap();
    assert_eq!(value[EXTENSIONS_KEY], json!([1, 2]));
}

/// A build without the field keeps the object through its unknown-key bag.
#[test]
fn a_build_without_the_field_keeps_it_through_its_unknown_bag() {
    #[derive(serde::Deserialize, serde::Serialize)]
    struct OldBuild {
        name: String,
        #[serde(default, flatten)]
        unknown: UnknownJson,
    }
    let old: OldBuild = serde_json::from_str(&format!(
        r#"{{"name":"P","extensions":{{"other":{OPAQUE}}}}}"#
    ))
    .unwrap();
    assert!(old.unknown.get(EXTENSIONS_KEY).is_some());
    let back = serde_json::to_value(&old).unwrap();
    assert!(back[EXTENSIONS_KEY]["other"].is_object());
}

#[test]
fn a_project_written_to_disk_keeps_the_value_through_write_project() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    std::fs::write(&path, project_text(&format!(r#"{{"other": {OPAQUE}}}"#))).unwrap();
    let data = parse_project(&path).unwrap();
    write_project(&path, &data).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&format!(r#""other": {OPAQUE}"#)), "{text}");
}

/// A file that repeats the top-level `extensions` key cannot be read as
/// raw text: the entry is kept whole as a parsed value (not byte for
/// byte), counts as unreadable and refuses a store, but is not dropped.
#[test]
fn a_repeated_extensions_key_is_kept_and_refuses_a_store() {
    let text = format!(
        r#"{{"format":"{SNXPRJ_FORMAT_V1}","name":"P","dir":"","schematic_root":null,"pcb_file":null,
           "extensions": {{"other": 1.50}}, "extensions": {{"other": 1.50}}}}"#
    );
    let mut data = load(&text);
    assert!(data.extensions.is_empty());
    assert!(data.has_unreadable_extension_data());
    assert!(matches!(
        data.set_extension_data("sample", Some(&json!(1))),
        Err(ExtensionDataError::Unreadable)
    ));
    let value: serde_json::Value = serde_json::from_str(&saved(&data)).unwrap();
    assert_eq!(value[EXTENSIONS_KEY], json!({"other": 1.5}));
}
