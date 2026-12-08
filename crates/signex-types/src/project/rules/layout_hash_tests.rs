//! The layout rules (#3666) in the rule-set hash: a rule set without them
//! hashes as before, with them the hash covers them.

use std::collections::BTreeMap;

use super::super::{LayoutRules, NetPolicy};
use super::{DrcRuleSet, ErcRules, rule_set_sha256, rules_sha256};

fn erc() -> ErcRules {
    ErcRules {
        severity: BTreeMap::from([("unused_pin".into(), "warning".into())]),
        ..Default::default()
    }
}

fn drc() -> DrcRuleSet {
    DrcRuleSet {
        severity: BTreeMap::from([("builtin::unconnected".into(), "error".into())]),
        ..Default::default()
    }
}

fn direct_default() -> LayoutRules {
    let mut layout = LayoutRules::default();
    layout.net_policies.default = NetPolicy::Direct;
    layout
}

#[test]
fn without_layout_rules_the_hash_is_the_old_one() {
    for drc in [DrcRuleSet::default(), drc()] {
        let old = rule_set_sha256(&erc(), &drc);
        assert_eq!(rules_sha256(&erc(), &drc, None), old);
        // A block that holds nothing is not written, so it is no content.
        assert_eq!(
            rules_sha256(&erc(), &drc, Some(&LayoutRules::default())),
            old
        );
    }
    assert_eq!(
        rules_sha256(&erc(), &DrcRuleSet::default(), None),
        erc().sha256_hex()
    );
}

#[test]
fn layout_rules_enter_the_hash() {
    for drc in [DrcRuleSet::default(), drc()] {
        let without = rules_sha256(&erc(), &drc, None);
        let with = rules_sha256(&erc(), &drc, Some(&direct_default()));
        assert_ne!(with, without);
        let mut label = direct_default();
        label.net_policies.default = NetPolicy::Label;
        assert_ne!(rules_sha256(&erc(), &drc, Some(&label)), with);
    }
}

/// Like `drc` (#2307), the layout block joins the hashed object as its own
/// key: `{"erc": .., "layout": ..}`, and `drc` beside it when it has one.
#[test]
fn the_hashed_object_names_the_layout_block() {
    use sha2::{Digest, Sha256};
    let layout = direct_default();
    let expected = format!("{{\"erc\":{},\"layout\":{}}}", json(&erc()), json(&layout));
    assert_eq!(
        rules_sha256(&erc(), &DrcRuleSet::default(), Some(&layout)),
        format!("{:x}", Sha256::digest(expected))
    );
    let expected = format!(
        "{{\"erc\":{},\"drc\":{},\"layout\":{}}}",
        json(&erc()),
        json(&drc()),
        json(&layout)
    );
    assert_eq!(
        rules_sha256(&erc(), &drc(), Some(&layout)),
        format!("{:x}", Sha256::digest(expected))
    );
}

/// Compact JSON of a value, for spelling out the hashed object by hand.
fn json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).unwrap()
}
