//! #3666: the layout rule and module edits the catalog commands run. A
//! module id comes from its title and stays unique; a part belongs to one
//! module; an emptied sheet rule is dropped; a refused edit names why.

use super::*;

fn list(text: &str) -> Vec<String> {
    member_list(text)
}

#[test]
fn a_module_id_is_a_slug_of_its_title_made_unique() {
    let mut layout = ProjectLayout::default();
    let (first, _) = layout
        .create_module(" Power -- supply! ", &list("U1"), None)
        .unwrap();
    let (second, moved) = layout
        .create_module("Power supply", &list("U1,U2"), Some("U1"))
        .unwrap();
    let (third, _) = layout.create_module("**", &list("U3"), None).unwrap();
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
        layout.create_module("IO", &list("U1"), Some("U2")),
        Err(LayoutEditProblem::CoreNotMember {
            id: "io".into(),
            core: "U2".into(),
        })
    );
    assert_eq!(
        layout.create_module(" ", &list("U1"), None),
        Err(LayoutEditProblem::NoTitle)
    );
    assert_eq!(
        layout.create_module("IO", &list(" , "), None),
        Err(LayoutEditProblem::NoMembers)
    );
    assert!(layout.modules.is_empty(), "a refused edit changes nothing");
    layout
        .create_module("IO", &list("U1,U2"), Some("U1"))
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

/// #4142: a keepout's grip drag places it anew; the name, the order of the
/// rule's keepouts and a bad place are kept or refused.
#[test]
fn a_keepout_is_placed_anew_in_its_rule() {
    let mut rules = LayoutRules::default();
    let a4 = SheetRuleScope::parse("size:A4").unwrap();
    for name in ["logo", "strip"] {
        let keepout = Keepout {
            name: name.into(),
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
            unknown: UnknownJson::default(),
        };
        rules.add_keepout(&a4, keepout).unwrap();
    }
    rules
        .set_keepout_place(&a4, "logo", [5.0, 6.0, 7.0, 8.0])
        .unwrap();
    let logo = &rules.sheet[0].keepouts[0];
    assert_eq!(
        (logo.name.as_str(), logo.x, logo.y, logo.w, logo.h),
        ("logo", 5.0, 6.0, 7.0, 8.0)
    );
    assert_eq!(rules.sheet[0].keepouts[1].name, "strip");
    assert_eq!(
        rules.set_keepout_place(&a4, "logo", [0.0, 0.0, 0.0, 1.0]),
        Err(LayoutEditProblem::NotPositive {
            operand: "w",
            value: 0.0,
        })
    );
    assert_eq!(
        rules.set_keepout_place(&a4, "none", [0.0, 0.0, 1.0, 1.0]),
        Err(LayoutEditProblem::MissingKeepout {
            scope: "size:A4".into(),
            name: "none".into(),
        })
    );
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
