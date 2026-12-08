//! A rule profile carries the project's layout rules (#3666): read, written
//! back, and part of the content hash; a profile without them is as before.

use super::*;
use crate::project::{LayoutRules, NetPolicy, rules_sha256};

const WITH_LAYOUT: &str = r#"{
  "schema": 1,
  "name": "Company",
  "version": "2",
  "erc": { "severity": { "unused_pin": "warning" } },
  "layout": {
    "net_policies": { "default": "label", "nets": { "SDA": "direct" } },
    "sheet": [ { "applies": "other", "min_spacing_mm": 2.54 } ]
  }
}"#;

#[test]
fn a_profile_reads_and_writes_its_layout_rules() {
    let profile = RuleProfile::from_json_bytes(WITH_LAYOUT.as_bytes()).unwrap();
    let layout = profile.layout.as_ref().expect("layout rules");
    assert_eq!(layout.policy_for("SDA", None), NetPolicy::Direct);
    assert_eq!(layout.policy_for("OTHER", None), NetPolicy::Label);
    let again = RuleProfile::from_json_bytes(&profile.to_json_bytes()).unwrap();
    assert_eq!(again, profile);
    // No schema bump: an older build keeps the key in its unknown bag.
    assert_eq!(again.written_schema(), Some(RULE_PROFILE_SCHEMA_V1));
}

#[test]
fn the_layout_rules_are_part_of_the_content_hash() {
    let profile = RuleProfile::from_json_bytes(WITH_LAYOUT.as_bytes()).unwrap();
    assert_eq!(
        profile.content_sha256(),
        rules_sha256(&profile.erc, &profile.drc, profile.layout.as_ref())
    );
    let mut without = profile.clone();
    without.layout = None;
    assert_ne!(profile.content_sha256(), without.content_sha256());
    assert_eq!(
        without.content_sha256(),
        super::super::rule_set_sha256(&without.erc, &without.drc)
    );
}

#[test]
fn a_profile_without_layout_rules_writes_no_layout_key() {
    let mut profile = RuleProfile::new("C", "1", Default::default());
    assert!(profile.layout.is_none());
    profile.layout = Some(LayoutRules::default());
    let json: serde_json::Value = serde_json::from_slice(&profile.to_json_bytes()).unwrap();
    assert!(json.get("layout").is_none(), "{json}");
}

#[test]
fn a_layout_value_the_rules_cannot_hold_refuses_the_profile() {
    let bad = WITH_LAYOUT.replace("2.54", "0.0");
    assert!(matches!(
        RuleProfile::from_json_bytes(bad.as_bytes()),
        Err(RuleProfileError::Parse(_))
    ));
}
