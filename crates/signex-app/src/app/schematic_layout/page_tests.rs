//! #3666, mockup rows m232 and m233: the ERC dialog's Layout page edits a
//! draft with the commands' edits and stores it on Apply through the
//! commands' path, so the page and the agent channel leave the same rules,
//! one undo step per Apply. The canvas Drawing Policy menu sets a policy at
//! once, one step each.

use signex_types::project::{NetPolicy, PolicyTarget, SheetRuleScope};

use super::fixture_tests::{NET, command, layout_rules, sheet_app, sheet_path};
use super::{
    ErcPage, KeepoutField, LayoutFocus, LayoutRulesMsg, LayoutSection, PolicyChoice, SheetCell,
};
use crate::app::{ErcMsg, Message, Signex};

fn send(app: &mut Signex, msg: LayoutRulesMsg) {
    let _ = app.update(Message::Erc(ErcMsg::Layout(msg)));
}

fn open_page(app: &mut Signex, section: LayoutSection) {
    send(
        app,
        LayoutRulesMsg::PageOpened {
            section,
            focus: None,
        },
    );
}

#[test]
fn the_page_edits_leave_the_rules_the_commands_leave_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut page_app = sheet_app(&dir);
    open_page(&mut page_app, LayoutSection::NetPolicies);
    assert!(page_app.ui_state.erc_dialog_open, "the dialog opened");
    assert_eq!(page_app.ui_state.schematic_layout.erc_page, ErcPage::Layout);
    let net = PolicyTarget::Net(NET.to_string());
    send(
        &mut page_app,
        LayoutRulesMsg::DefaultPolicyPicked(NetPolicy::Label),
    );
    send(&mut page_app, LayoutRulesMsg::RowAdded(net.clone()));
    send(
        &mut page_app,
        LayoutRulesMsg::RowPolicyPicked(net, NetPolicy::Power),
    );
    send(
        &mut page_app,
        LayoutRulesMsg::SectionPicked(LayoutSection::SheetRules),
    );
    let a4 = SheetRuleScope::Size("A4".into());
    send(&mut page_app, LayoutRulesMsg::ScopeAdded(a4));
    send(
        &mut page_app,
        LayoutRulesMsg::CellEdited(SheetCell::Spacing, "2.54".into()),
    );
    send(&mut page_app, LayoutRulesMsg::KeepoutAdded);
    send(
        &mut page_app,
        LayoutRulesMsg::CellEdited(SheetCell::Keepout(0, KeepoutField::X), "20".into()),
    );
    assert_eq!(
        layout_rules(&page_app),
        None,
        "nothing is stored before Apply"
    );
    send(&mut page_app, LayoutRulesMsg::Applied);

    let other = tempfile::tempdir().unwrap();
    let mut command_app = sheet_app(&other);
    let _ = command(
        &mut command_app,
        "set_net_drawing_policy",
        &["target=default", "policy=label"],
    );
    let _ = command(
        &mut command_app,
        "set_net_drawing_policy",
        &["target=net:SDA", "policy=power"],
    );
    let _ = command(
        &mut command_app,
        "set_sheet_rule",
        &["applies=size:A4", "min_spacing=2.54"],
    );
    let _ = command(
        &mut command_app,
        "add_sheet_keepout",
        &[
            "applies=size:A4",
            "name=Keepout 1",
            "x=20",
            "y=0",
            "w=20",
            "h=10",
        ],
    );
    let stored = layout_rules(&page_app);
    assert!(stored.is_some(), "Apply stored the rules");
    assert_eq!(stored, layout_rules(&command_app));

    assert!(page_app.undo_project_rules(), "Apply is one step");
    assert_eq!(layout_rules(&page_app), None);
    assert!(!page_app.undo_project_rules(), "and only one");
}

#[test]
fn a_cell_the_rules_cannot_take_keeps_apply_from_storing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    open_page(&mut app, LayoutSection::SheetRules);
    send(
        &mut app,
        LayoutRulesMsg::CellEdited(SheetCell::Spacing, "-1".into()),
    );
    send(&mut app, LayoutRulesMsg::Applied);
    assert_eq!(layout_rules(&app), None);
    let page = app.ui_state.schematic_layout.page.as_ref().expect("page");
    assert_eq!(
        page.cells.get(&SheetCell::Spacing).map(String::as_str),
        Some("-1"),
        "the refused value stays in its cell"
    );
}

#[test]
fn cancel_drops_the_draft_and_reset_takes_the_shipped_rules() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    open_page(&mut app, LayoutSection::NetPolicies);
    send(
        &mut app,
        LayoutRulesMsg::DefaultPolicyPicked(NetPolicy::Port),
    );
    send(&mut app, LayoutRulesMsg::ResetToShipped);
    let shipped = signex_erc::project_rules::profile::builtin_profile()
        .layout
        .unwrap_or_default();
    let page = app.ui_state.schematic_layout.page.as_ref().expect("page");
    assert_eq!(page.draft, shipped);
    send(
        &mut app,
        LayoutRulesMsg::DefaultPolicyPicked(NetPolicy::Port),
    );
    send(&mut app, LayoutRulesMsg::Cancelled);
    assert!(app.ui_state.schematic_layout.page.is_none());
    assert!(!app.ui_state.erc_dialog_open);
    assert_eq!(layout_rules(&app), None);
}

#[test]
fn the_canvas_policy_menu_sets_a_policy_one_undo_step_each() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let net = PolicyTarget::Net(NET.to_string());
    send(
        &mut app,
        LayoutRulesMsg::PolicyChosen {
            target: net.clone(),
            choice: PolicyChoice::Set(NetPolicy::Port),
        },
    );
    let rules = layout_rules(&app).expect("set");
    assert_eq!(rules.net_policies.nets.get(NET), Some(&NetPolicy::Port));
    send(
        &mut app,
        LayoutRulesMsg::PolicyChosen {
            target: net,
            choice: PolicyChoice::UseNetClass,
        },
    );
    assert_eq!(layout_rules(&app), None, "the net follows its class again");
    assert!(app.undo_project_rules(), "Use net class is one step");
    let rules = layout_rules(&app).expect("back");
    assert_eq!(rules.net_policies.nets.get(NET), Some(&NetPolicy::Port));
    assert!(app.undo_project_rules(), "the pick is one step");
    assert_eq!(layout_rules(&app), None);
}

/// Mockup row m235: Edit Sheet Rules… on a finding opens the page on the
/// rule its sheet is checked with; Edit Drawing Policy… on the net's row.
#[test]
fn a_finding_opens_the_page_on_its_sheet_or_its_net() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let path = sheet_path(&app);
    send(
        &mut app,
        LayoutRulesMsg::PageOpened {
            section: LayoutSection::SheetRules,
            focus: Some(LayoutFocus::Sheet(path)),
        },
    );
    let page = app.ui_state.schematic_layout.page.as_ref().expect("page");
    assert_eq!(page.section, LayoutSection::SheetRules);
    assert_eq!(page.scope, SheetRuleScope::Size("A4".into()));
    assert!(page.scopes().contains(&page.scope));
    send(
        &mut app,
        LayoutRulesMsg::PageOpened {
            section: LayoutSection::NetPolicies,
            focus: Some(LayoutFocus::Net(NET.into())),
        },
    );
    let page = app.ui_state.schematic_layout.page.as_ref().expect("page");
    assert_eq!(page.focus, Some(PolicyTarget::Net(NET.into())));
    assert_eq!(page.find, NET);
}
