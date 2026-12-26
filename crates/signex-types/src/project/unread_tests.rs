//! #4210, Caner (2026-12-22): a project setting whose stored value this
//! build cannot read opens with the default, is named as unread, is written
//! back unchanged by a save, and is replaced by a change of the setting.

use std::path::Path;

use super::{UnreadSetting, UnreadValue};
use crate::project::{FabOutputKinds, ProjectData, encode_project, parse_project_bytes};

const FAB_OUTPUTS: &str = r#"{
  "active_variant": null,
  "dir": "",
  "enable_git": false,
  "fab_outputs": {
    "step": "yes"
  },
  "format": "snxprj/1",
  "libraries": [],
  "name": "P",
  "pcb_file": null,
  "schematic_root": null,
  "sheets": [],
  "variant_definitions": []
}"#;

const ROUTER_TOOL: &str = r#"{
  "active_variant": null,
  "dir": "",
  "enable_git": false,
  "format": "snxprj/1",
  "libraries": [],
  "name": "P",
  "pcb_file": null,
  "router_tool_diameter": "wide",
  "schematic_root": null,
  "sheets": [],
  "variant_definitions": []
}"#;

const MIN_SLOT: &str = r#"{
  "active_variant": null,
  "dir": "",
  "enable_git": false,
  "format": "snxprj/1",
  "libraries": [],
  "name": "P",
  "pcb_file": null,
  "rules": {
    "min_slot": "0.8 mm",
    "schema": 2
  },
  "schematic_root": null,
  "sheets": [],
  "variant_definitions": []
}"#;

const NONE_SET: &str = r#"{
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

fn unread_text(data: &ProjectData, setting: UnreadSetting) -> Option<String> {
    data.unread(setting).map(UnreadValue::text)
}

#[test]
fn an_unreadable_fab_outputs_opens_with_the_defaults_and_is_kept_until_changed() {
    let mut data = opened(FAB_OUTPUTS);
    // Open: the defaults are in use, the value is named as unread.
    assert_eq!(data.fab_outputs, None);
    let named: Vec<_> = data.unread_settings().into_iter().map(|(s, _)| s).collect();
    assert_eq!(named, [UnreadSetting::FabOutputs]);
    assert_eq!(
        unread_text(&data, UnreadSetting::FabOutputs).as_deref(),
        Some(r#"{"step":"yes"}"#)
    );
    assert!(data.unknown.get("fab_outputs").is_none(), "no foreign key");
    // Save: the value is written back byte for byte, and reads back unread.
    assert_eq!(written(&data), FAB_OUTPUTS);
    assert_eq!(opened(&written(&data)).unread_settings().len(), 1);
    // Change: even a change to the defaults replaces it.
    let kept = data.unread(UnreadSetting::FabOutputs).cloned();
    data.set_fab_outputs(FabOutputKinds::default().stored());
    assert!(data.unread_settings().is_empty());
    assert_eq!(written(&data), NONE_SET);
    let step = FabOutputKinds {
        step: true,
        ..FabOutputKinds::default()
    };
    data.set_fab_outputs(Some(step));
    assert!(written(&data).contains("\"step\": true"));
    // Undo puts the kinds and the unread value back.
    data.restore_fab_outputs(None, kept);
    assert_eq!(written(&data), FAB_OUTPUTS);
}

#[test]
fn an_unreadable_router_tool_diameter_opens_with_none_and_is_kept_until_changed() {
    let mut data = opened(ROUTER_TOOL);
    assert_eq!(data.router_tool_diameter(), None);
    assert_eq!(
        unread_text(&data, UnreadSetting::RouterToolDiameter).as_deref(),
        Some("\"wide\"")
    );
    assert_eq!(data.unread_settings().len(), 1);
    assert_eq!(written(&data), ROUTER_TOOL);
    assert_eq!(opened(&written(&data)).unread_settings().len(), 1);

    let kept = data.unread(UnreadSetting::RouterToolDiameter).cloned();
    data.set_router_tool_diameter(Some(1.6));
    assert!(data.unread_settings().is_empty());
    assert_eq!(
        written(&data),
        ROUTER_TOOL.replace("\"wide\"", "1.6"),
        "the change replaces it"
    );
    data.restore_router_tool_diameter(None, kept);
    assert_eq!(written(&data), ROUTER_TOOL);
}

#[test]
fn an_unreadable_min_slot_opens_with_none_and_is_kept_until_changed() {
    let mut data = opened(MIN_SLOT);
    let rules = data.rules.as_ref().expect("the rules are read");
    assert!(!data.has_unreadable_rules(), "only the min slot is unread");
    assert_eq!(rules.min_slot(), None);
    assert_eq!(
        unread_text(&data, UnreadSetting::MinSlot).as_deref(),
        Some("\"0.8 mm\"")
    );
    assert_eq!(data.unread_settings().len(), 1);
    assert_eq!(written(&data), MIN_SLOT, "the value and schema 2 stay");
    assert_eq!(opened(&written(&data)).rules, data.rules);

    let before = data.rules.clone();
    data.rules.as_mut().unwrap().set_min_slot(Some(0.6));
    assert!(data.unread_settings().is_empty());
    assert_eq!(written(&data), MIN_SLOT.replace("\"0.8 mm\"", "0.6"));
    // The rules' undo step holds the whole section, the unread value too.
    data.rules = before;
    assert_eq!(written(&data), MIN_SLOT);
}

#[test]
fn a_project_without_the_settings_names_none_and_saves_byte_for_byte() {
    let data = opened(NONE_SET);
    assert!(data.unread_settings().is_empty());
    assert_eq!(written(&data), NONE_SET);
}

#[test]
fn readable_settings_are_not_unread() {
    let fab = opened(&FAB_OUTPUTS.replace("\"yes\"", "true"));
    assert!(fab.unread_settings().is_empty());
    assert!(fab.fab_outputs.is_some_and(|kinds| kinds.step));
    let router = ROUTER_TOOL.replace("\"wide\"", "1.6");
    let slot = MIN_SLOT.replace("\"0.8 mm\"", "0.8");
    for json in [router, slot] {
        let data = opened(&json);
        assert!(data.unread_settings().is_empty(), "{json}");
        assert_eq!(written(&data), json);
    }
}
