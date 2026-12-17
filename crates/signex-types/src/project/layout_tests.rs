//! #3666: modules in the project's top-level `layout` key. Read and written
//! back byte for byte, kept by a build that does not know the key, and a
//! module set that breaks ownership is kept unread instead of applied.

use super::*;

const WITH_MODULES: &str = r#"{
  "active_variant": null,
  "dir": "",
  "enable_git": false,
  "format": "snxprj/1",
  "layout": {
    "modules": [
      {
        "core": "U1",
        "id": "psu",
        "members": [
          "U1",
          "C1",
          "C2"
        ],
        "title": "Power supply"
      },
      {
        "id": "io",
        "members": [
          "J1"
        ],
        "title": "Connectors"
      }
    ]
  },
  "libraries": [],
  "name": "P",
  "pcb_file": null,
  "schematic_root": null,
  "sheets": [],
  "variant_definitions": []
}"#;

const WITHOUT_LAYOUT: &str = r#"{
  "active_variant": null,
  "dir": "",
  "enable_git": false,
  "format": "snxprj/1",
  "libraries": [],
  "name": "P",
  "pcb_file": null,
  "schematic_root": null,
  "sheets": [],
  "variant_definitions": []
}"#;

fn opened(json: &str) -> ProjectData {
    parse_project_bytes(Path::new("P.snxprj"), json.as_bytes(), |_| false).unwrap()
}

fn written(data: &ProjectData) -> String {
    String::from_utf8(encode_project(data).unwrap()).unwrap()
}

fn module(id: &str, core: Option<&str>, members: &[&str]) -> Module {
    Module {
        id: id.into(),
        title: String::new(),
        core: core.map(str::to_string),
        members: members.iter().map(|m| (*m).to_string()).collect(),
        unknown: UnknownJson::default(),
    }
}

fn layout_of(modules: Vec<Module>) -> ProjectLayout {
    ProjectLayout {
        modules,
        unknown: UnknownJson::default(),
    }
}

#[test]
fn modules_read_and_write_back_byte_for_byte() {
    let data = opened(WITH_MODULES);
    assert!(!data.has_unreadable_layout());
    assert!(data.unknown.get("layout").is_none(), "read, not kept");
    let layout = data.layout.as_ref().expect("the modules are read");
    assert_eq!(layout.modules.len(), 2);
    assert_eq!(layout.modules[0].id, "psu");
    assert_eq!(layout.modules[0].title, "Power supply");
    assert_eq!(layout.modules[0].core.as_deref(), Some("U1"));
    assert_eq!(layout.modules[0].members, ["U1", "C1", "C2"]);
    assert_eq!(layout.modules[1].core, None);
    assert_eq!(written(&data), WITH_MODULES);
}

#[test]
fn a_project_without_modules_writes_no_layout_key() {
    let data = opened(WITHOUT_LAYOUT);
    assert!(data.layout.is_none());
    assert_eq!(written(&data), WITHOUT_LAYOUT);

    let mut empty = opened(WITHOUT_LAYOUT);
    empty.layout = Some(ProjectLayout::default());
    assert_eq!(written(&empty), WITHOUT_LAYOUT);
}

/// A build without the field reads the project with every key it does not
/// declare in its unknown bag, and writes the bag back.
#[test]
fn an_older_build_keeps_the_layout_key_and_writes_it_back() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct OlderProject {
        name: String,
        dir: String,
        schematic_root: Option<String>,
        pcb_file: Option<String>,
        #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
        unknown: UnknownJson,
    }
    let data = opened(WITH_MODULES);
    let saved: Value = serde_json::from_str(&written(&data)).unwrap();
    let older: OlderProject = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(older.unknown.get("layout"), Some(&saved["layout"]));
    assert_eq!(serde_json::to_value(&older).unwrap(), saved);
}

#[test]
fn a_part_in_two_modules_is_refused_naming_the_part_and_both_modules() {
    let layout = layout_of(vec![
        module("psu", None, &["U1", "C1"]),
        module("io", None, &["J1", "C1"]),
    ]);
    let problem = layout.check().unwrap_err();
    let text = problem.to_string();
    assert!(text.contains("C1"), "{text}");
    assert!(text.contains("psu") && text.contains("io"), "{text}");
}

#[test]
fn a_part_listed_twice_in_one_module_is_refused() {
    let layout = layout_of(vec![module("psu", None, &["U1", "U1"])]);
    let text = layout.check().unwrap_err().to_string();
    assert!(text.contains("U1") && text.contains("psu"), "{text}");
}

#[test]
fn a_core_that_is_not_a_member_is_refused() {
    let layout = layout_of(vec![module("psu", Some("U2"), &["U1", "C1"])]);
    let text = layout.check().unwrap_err().to_string();
    assert!(text.contains("U2") && text.contains("psu"), "{text}");
}

#[test]
fn two_modules_with_one_id_are_refused() {
    let layout = layout_of(vec![
        module("psu", None, &["U1"]),
        module("psu", None, &["U2"]),
    ]);
    let text = layout.check().unwrap_err().to_string();
    assert!(text.contains("psu"), "{text}");
}

#[test]
fn a_valid_module_set_passes() {
    let data = opened(WITH_MODULES);
    assert_eq!(data.layout.as_ref().unwrap().check(), Ok(()));
}

/// A refused module set does not stop the project from opening: it is kept
/// as written, not applied, and written back unchanged.
#[test]
fn a_refused_module_set_is_kept_unread_and_written_back_unchanged() {
    for (from, to) in [
        ("\"J1\"", "\"C1\""),
        ("\"core\": \"U1\"", "\"core\": \"U9\""),
        ("\"id\": \"io\"", "\"id\": \"psu\""),
        ("\"title\": \"Connectors\"", "\"title\": 5"),
    ] {
        let bad = WITH_MODULES.replace(from, to);
        assert_ne!(bad, WITH_MODULES, "{to}");
        let data = opened(&bad);
        assert!(data.layout.is_none(), "{to}");
        assert!(data.has_unreadable_layout(), "{to}");
        assert_eq!(written(&data), bad, "{to}");
    }
}

/// Modules set in this session replace a module set kept unread: one
/// `layout` key is written, the one set.
#[test]
fn modules_set_over_a_kept_layout_replace_it() {
    let bad = WITH_MODULES.replace("\"J1\"", "\"C1\"");
    let mut data = opened(&bad);
    assert!(data.has_unreadable_layout());
    data.layout = Some(layout_of(vec![module("io", None, &["J1"])]));
    let text = written(&data);
    assert_eq!(text.matches("\"layout\"").count(), 1);
    let back = opened(&text);
    assert_eq!(back.layout, data.layout);
    assert!(!back.has_unreadable_layout());
}

#[test]
fn keys_a_newer_build_adds_to_a_module_are_kept() {
    let newer = WITH_MODULES.replace(
        "\"title\": \"Connectors\"",
        "\"title\": \"Connectors\",\n        \"zone\": \"left\"",
    );
    let data = opened(&newer);
    let io = &data.layout.as_ref().unwrap().modules[1];
    assert_eq!(io.unknown.get("zone"), Some(&serde_json::json!("left")));
    assert_eq!(written(&data), newer);
}
