//! #3666: net drawing policies and sheet rules in the `rules` section. The
//! section is written at schema 3 only while they hold something, reads and
//! writes back byte for byte, and a build that cannot read it keeps it.

use super::*;

const WITH_LAYOUT_RULES: &str = r#"{
  "active_variant": null,
  "dir": "",
  "enable_git": false,
  "format": "snxprj/1",
  "libraries": [],
  "name": "P",
  "pcb_file": null,
  "rules": {
    "layout": {
      "net_policies": {
        "classes": {
          "Power": "power"
        },
        "default": "label",
        "nets": {
          "SDA": "direct",
          "USB_DP": "port",
          "VBUS": "none"
        }
      },
      "sheet": [
        {
          "applies": {
            "template": "acme_a4"
          },
          "keepouts": [
            {
              "h": 20.0,
              "name": "Legend",
              "w": 60.0,
              "x": 0.0,
              "y": 0.0
            },
            {
              "h": 15.5,
              "name": "",
              "w": 40.25,
              "x": 120.0,
              "y": 160.0
            }
          ],
          "min_spacing_mm": 2.54
        },
        {
          "applies": {
            "size": "A4"
          },
          "min_spacing_mm": 5.08
        },
        {
          "applies": "other"
        }
      ]
    },
    "schema": 3
  },
  "schematic_root": null,
  "sheets": [],
  "variant_definitions": []
}"#;

const AT_SCHEMA_1: &str = r#"{
  "active_variant": null,
  "dir": "",
  "enable_git": false,
  "format": "snxprj/1",
  "libraries": [],
  "name": "P",
  "pcb_file": null,
  "rules": {
    "schema": 1
  },
  "schematic_root": null,
  "sheets": [],
  "variant_definitions": []
}"#;

const AT_SCHEMA_2: &str = r#"{
  "active_variant": null,
  "dir": "",
  "enable_git": false,
  "format": "snxprj/1",
  "libraries": [],
  "name": "P",
  "pcb_file": null,
  "rules": {
    "min_slot": 0.8,
    "schema": 2
  },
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

fn layout_rules(data: &ProjectData) -> &LayoutRules {
    data.rules
        .as_ref()
        .expect("the rules are read")
        .layout
        .as_ref()
        .expect("the layout rules are read")
}

#[test]
fn layout_rules_read_and_write_back_byte_for_byte_at_schema_3() {
    let data = opened(WITH_LAYOUT_RULES);
    assert!(!data.has_unreadable_rules(), "schema 3 is read");
    let layout = layout_rules(&data);
    assert_eq!(layout.net_policies.default, NetPolicy::Label);
    assert_eq!(layout.net_policies.classes["Power"], NetPolicy::Power);
    assert_eq!(layout.net_policies.nets["SDA"], NetPolicy::Direct);
    assert_eq!(layout.net_policies.nets["USB_DP"], NetPolicy::Port);
    assert_eq!(layout.net_policies.nets["VBUS"], NetPolicy::None);
    assert_eq!(layout.sheet.len(), 3);
    assert_eq!(
        layout.sheet[0].applies,
        SheetRuleScope::Template("acme_a4".into())
    );
    assert_eq!(layout.sheet[1].applies, SheetRuleScope::Size("A4".into()));
    assert_eq!(layout.sheet[2].applies, SheetRuleScope::Other);
    assert_eq!(layout.sheet[0].min_spacing_mm, Some(2.54));
    assert_eq!(layout.sheet[0].keepouts[0].name, "Legend");
    assert_eq!(layout.sheet[0].keepouts[1].w, 40.25);
    assert!(layout.sheet[2].keepouts.is_empty());
    assert_eq!(written(&data), WITH_LAYOUT_RULES);
    assert_eq!(opened(&written(&data)).rules, data.rules);
}

#[test]
fn a_section_without_layout_rules_writes_back_at_schema_1_or_2_as_today() {
    for fixture in [AT_SCHEMA_1, AT_SCHEMA_2] {
        let data = opened(fixture);
        assert!(data.rules.as_ref().unwrap().layout.is_none());
        assert_eq!(written(&data), fixture);
    }
}

#[test]
fn removing_the_layout_rules_writes_schema_1_again_or_2_with_a_min_slot() {
    let mut data = opened(WITH_LAYOUT_RULES);
    data.rules.as_mut().unwrap().layout = None;
    assert_eq!(written(&data), AT_SCHEMA_1);
    data.rules.as_mut().unwrap().set_min_slot(Some(0.8));
    assert_eq!(written(&data), AT_SCHEMA_2);
}

#[test]
fn an_empty_layout_block_is_not_written_and_does_not_raise_the_schema() {
    let mut data = opened(AT_SCHEMA_1);
    data.rules.as_mut().unwrap().layout = Some(LayoutRules::default());
    assert_eq!(written(&data), AT_SCHEMA_1);
}

#[test]
fn the_written_schema_is_3_only_while_layout_rules_hold_something() {
    let mut rules = ProjectRules::default();
    assert_eq!(rules.written_schema(), Some(RULES_SCHEMA_V1));
    rules.set_min_slot(Some(0.8));
    assert_eq!(
        rules.written_schema(),
        Some(RULES_SCHEMA_V2),
        "min slot alone"
    );
    let mut layout = LayoutRules::default();
    layout
        .net_policies
        .nets
        .insert("GND".into(), NetPolicy::Power);
    rules.layout = Some(layout);
    assert_eq!(rules.written_schema(), Some(RULES_SCHEMA_V3));
    rules.set_min_slot(None);
    assert_eq!(rules.written_schema(), Some(RULES_SCHEMA_V3));
    rules.layout = None;
    rules.schema = Some(RULES_SCHEMA_V3);
    assert_eq!(rules.written_schema(), Some(RULES_SCHEMA_V1));
    assert!(rules.is_supported_schema());
}

/// A build that reads rules up to schema 2 refuses a 3 and keeps it verbatim
/// (#1180); the same path in this build, one schema later, shows the bytes
/// survive with the layout rules inside.
#[test]
fn a_build_that_cannot_read_the_schema_keeps_the_section_byte_for_byte() {
    let data = opened(WITH_LAYOUT_RULES);
    let value: Value = serde_json::from_str(&written(&data)).unwrap();
    assert!(value["rules"]["schema"].as_u64().unwrap() > u64::from(RULES_SCHEMA_V2));

    let later = WITH_LAYOUT_RULES.replace("\"schema\": 3", "\"schema\": 4");
    let kept = opened(&later);
    assert!(kept.rules.is_none());
    assert!(kept.has_unreadable_rules());
    assert_eq!(written(&kept), later);
}

#[test]
fn a_net_takes_its_own_policy_then_its_class_then_the_default() {
    let data = opened(WITH_LAYOUT_RULES);
    let layout = layout_rules(&data);
    assert_eq!(layout.policy_for("SDA", Some("Power")), NetPolicy::Direct);
    assert_eq!(layout.policy_for("VBUS", Some("Power")), NetPolicy::None);
    assert_eq!(layout.policy_for("3V3", Some("Power")), NetPolicy::Power);
    assert_eq!(layout.policy_for("3V3", Some("Signal")), NetPolicy::Label);
    assert_eq!(layout.policy_for("3V3", None), NetPolicy::Label);
    assert_eq!(
        LayoutRules::default().policy_for("SDA", None),
        NetPolicy::None,
        "not checked by default"
    );
}

#[test]
fn a_sheet_takes_its_template_rule_then_its_size_rule_then_other() {
    let data = opened(WITH_LAYOUT_RULES);
    let layout = layout_rules(&data);
    let applies = |template: Option<&str>, size: &str| {
        layout
            .sheet_rule_for(template, size)
            .map(|rule| rule.applies.clone())
    };
    assert_eq!(
        applies(Some("acme_a4"), "A3"),
        Some(SheetRuleScope::Template("acme_a4".into()))
    );
    assert_eq!(
        applies(Some("acme_a3"), "A4"),
        Some(SheetRuleScope::Size("A4".into()))
    );
    assert_eq!(applies(None, "A4"), Some(SheetRuleScope::Size("A4".into())));
    assert_eq!(applies(None, "Letter"), Some(SheetRuleScope::Other));
    assert_eq!(LayoutRules::default().sheet_rule_for(None, "A4"), None);
}

/// A value the rules cannot hold keeps the whole section unread and written
/// back as it was, as any other bad `rules` value does (#1180).
#[test]
fn a_bad_layout_rule_value_keeps_the_section_unread_and_unchanged() {
    for (from, to) in [
        ("\"w\": 60.0", "\"w\": 0.0"),
        ("\"h\": 20.0", "\"h\": -20.0"),
        ("\"min_spacing_mm\": 2.54", "\"min_spacing_mm\": 0.0"),
        ("\"SDA\": \"direct\"", "\"SDA\": \"bus\""),
        ("\"applies\": \"other\"", "\"applies\": \"every\""),
    ] {
        let bad = WITH_LAYOUT_RULES.replace(from, to);
        assert_ne!(bad, WITH_LAYOUT_RULES, "{to}");
        let data = opened(&bad);
        assert!(data.has_unreadable_rules(), "{to}");
        assert_eq!(written(&data), bad, "{to}");
    }
}

#[test]
fn a_refused_layout_rule_names_the_field() {
    let data = opened(WITH_LAYOUT_RULES);
    let mut layout = layout_rules(&data).clone();
    assert_eq!(layout.check(), Ok(()));

    layout.sheet[0].keepouts[1].x = f64::NAN;
    let problem = layout.check().unwrap_err();
    assert!(
        problem.to_string().contains("sheet[0].keepouts[1].x"),
        "{problem}"
    );

    layout.sheet[0].keepouts[1].x = 0.0;
    layout.sheet[0].keepouts[0].h = f64::INFINITY;
    let problem = layout.check().unwrap_err();
    assert!(
        problem.to_string().contains("sheet[0].keepouts[0].h"),
        "{problem}"
    );

    layout.sheet[0].keepouts[0].h = 1.0;
    layout.sheet[1].min_spacing_mm = Some(-1.0);
    let problem = layout.check().unwrap_err();
    assert!(
        problem.to_string().contains("sheet[1].min_spacing_mm"),
        "{problem}"
    );
}

#[test]
fn keys_a_newer_build_adds_inside_the_layout_rules_are_kept() {
    let newer = WITH_LAYOUT_RULES.replace(
        "\"applies\": \"other\"",
        "\"applies\": \"other\",\n          \"zone\": {\n            \"a\": 1\n          }",
    );
    let data = opened(&newer);
    assert!(!data.has_unreadable_rules());
    assert!(layout_rules(&data).sheet[2].unknown.get("zone").is_some());
    assert_eq!(written(&data), newer);
}
