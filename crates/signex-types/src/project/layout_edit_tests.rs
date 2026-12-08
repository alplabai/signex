//! #3666: the layout rule and module edits the catalog commands run. A
//! module id comes from its title and stays unique; a part belongs to one
//! module; an emptied sheet rule is dropped; a refused edit names why.

use std::collections::BTreeSet;

use super::*;

fn parts() -> BTreeSet<String> {
    ["U1", "U2", "U3"].into_iter().map(String::from).collect()
}

fn list(text: &str) -> Vec<String> {
    member_list(text)
}

#[test]
fn a_module_id_is_a_slug_of_its_title_made_unique() {
    let mut layout = ProjectLayout::default();
    let (first, _) = layout
        .create_module(" Power -- supply! ", &list("U1"), None, &parts())
        .unwrap();
    let (second, moved) = layout
        .create_module("Power supply", &list("U1,U2"), Some("U1"), &parts())
        .unwrap();
    let (third, _) = layout
        .create_module("**", &list("U3"), None, &parts())
        .unwrap();
    assert_eq!(
        (first.as_str(), second.as_str(), third.as_str()),
        ("power_supply", "power_supply_2", "module")
    );
    assert_eq!(
        moved,
        [MovedPart {
            part: "U1".into(),
            from: "power_supply".into(),
            was_core: false,
        }]
    );
    layout.rename_module("power_supply", "Rails").unwrap();
    assert_eq!(layout.module("power_supply").unwrap().title, "Rails");
    assert_eq!(layout.check(), Ok(()));
}

#[test]
fn a_module_edit_refuses_what_ownership_cannot_hold() {
    let mut layout = ProjectLayout::default();
    assert_eq!(
        layout.create_module("IO", &list("U1,U7"), None, &parts()),
        Err(LayoutEditProblem::UnknownPart { part: "U7".into() })
    );
    assert_eq!(
        layout.create_module("IO", &list("U1"), Some("U2"), &parts()),
        Err(LayoutEditProblem::CoreNotMember {
            id: "io".into(),
            core: "U2".into(),
        })
    );
    assert_eq!(
        layout.create_module(" ", &list("U1"), None, &parts()),
        Err(LayoutEditProblem::NoTitle)
    );
    assert_eq!(
        layout.create_module("IO", &list(" , "), None, &parts()),
        Err(LayoutEditProblem::NoMembers)
    );
    assert!(layout.modules.is_empty(), "a refused edit changes nothing");
    layout
        .create_module("IO", &list("U1,U2"), Some("U1"), &parts())
        .unwrap();
    assert_eq!(
        layout.remove_module_members("io", &list("U3")),
        Err(LayoutEditProblem::NotMember {
            id: "io".into(),
            part: "U3".into(),
        })
    );
    layout.remove_module_members("io", &list("U1")).unwrap();
    assert_eq!(layout.module("io").unwrap().core, None, "its core left");
    assert_eq!(
        layout.delete_module("nope"),
        Err(LayoutEditProblem::UnknownModule { id: "nope".into() })
    );
}

#[test]
fn sheet_rules_are_made_on_first_use_and_dropped_when_emptied() {
    let mut rules = LayoutRules::default();
    let a4 = SheetRuleScope::parse("size:A4").unwrap();
    let keepout = |name: &str, w: f64| Keepout {
        name: name.into(),
        x: 0.0,
        y: 0.0,
        w,
        h: 10.0,
        unknown: UnknownJson::default(),
    };
    rules.add_keepout(&a4, keepout("logo", 20.0)).unwrap();
    assert_eq!(
        rules.add_keepout(&a4, keepout(" logo ", 5.0)),
        Err(LayoutEditProblem::DuplicateKeepout {
            scope: "size:A4".into(),
            name: "logo".into(),
        })
    );
    assert_eq!(
        rules.add_keepout(&a4, keepout("strip", 0.0)),
        Err(LayoutEditProblem::NotPositive {
            operand: "w",
            value: 0.0,
        })
    );
    rules.set_min_spacing(&a4, Some(2.0)).unwrap();
    rules.remove_keepout(&a4, "logo").unwrap();
    assert_eq!(rules.sheet.len(), 1, "the spacing keeps the rule");
    rules.set_min_spacing(&a4, None).unwrap();
    assert!(rules.sheet.is_empty(), "an empty rule is dropped");
    assert_eq!(
        rules.remove_keepout(&a4, "logo"),
        Err(LayoutEditProblem::MissingKeepout {
            scope: "size:A4".into(),
            name: "logo".into(),
        })
    );
    assert_eq!(rules.check(), Ok(()));
}

#[test]
fn a_policy_of_none_removes_a_row_and_the_default_may_be_none() {
    let mut rules = LayoutRules::default();
    let net = PolicyTarget::parse("net:GND").unwrap();
    rules.set_net_policy(&net, NetPolicy::Power);
    rules.set_net_policy(&PolicyTarget::Default, NetPolicy::Label);
    assert!(rules.has_policy_row(&net));
    rules.set_net_policy(&net, NetPolicy::None);
    assert!(!rules.has_policy_row(&net));
    rules.set_net_policy(&PolicyTarget::Default, NetPolicy::None);
    assert!(rules.is_empty());
    assert_eq!(PolicyTarget::parse("net:"), None);
    assert_eq!(PolicyTarget::parse("bus:A"), None);
    assert_eq!(NetPolicy::from_word("wire"), None);
    assert_eq!(SheetRuleScope::parse("other"), Some(SheetRuleScope::Other));
}
