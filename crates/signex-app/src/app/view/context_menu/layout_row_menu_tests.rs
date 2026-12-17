//! #3666: the right-click menus of the Modules panel's modules, the Net
//! Classes panel's classes and the ERC panel's findings. A right-press
//! opens the menu at the pointer; each row closes it and runs the message
//! its button or canvas row sends, one undo step each; Esc closes it.

use signex_types::net_class::NetClass;
use signex_types::project::NetPolicy;
use signex_widgets::active_bar_dropdown::DropdownEntry;

use super::*;
use crate::app::schematic_layout::fixture_tests::{layout_rules, modules, select_parts, sheet_app};
use crate::app::schematic_layout::{ModulesMsg, RowMenuTarget};
use crate::app::{EditMsg, ErcMsg, Signex};

fn labels(rows: &[DropdownEntry<Message>]) -> Vec<String> {
    rows.iter()
        .map(|row| match row {
            DropdownEntry::Item(item) => item.label.clone(),
            _ => "-".to_string(),
        })
        .collect()
}

fn press(app: &mut Signex, rows: &[DropdownEntry<Message>], label: &str) {
    let message = rows
        .iter()
        .find_map(|row| match row {
            DropdownEntry::Item(item) if item.label == label => item.on_press.clone(),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no live row {label:?} in {:?}", labels(rows)));
    let _ = app.update(message);
}

/// The right-press of a panel row, as the panel sends it.
fn right_press(app: &mut Signex, target: RowMenuTarget) {
    let panel = crate::panels::modules::row_menu(target);
    let _ = app.update(Message::Dock(crate::dock::DockMessage::Panel(panel)));
}

#[test]
fn a_module_s_menu_holds_the_foot_s_actions_and_each_is_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    select_parts(&mut app, &["U1", "R1"]);
    let _ = app.update(Message::Edit(EditMsg::Modules(
        ModulesMsg::NewFromSelectionRequested,
    )));
    let id = modules(&app)[0].id.clone();
    app.interaction_state.last_mouse_pos = (120.0, 80.0);
    right_press(&mut app, RowMenuTarget::Module(id.clone()));
    let menu = app
        .ui_state
        .schematic_layout
        .row_menu
        .clone()
        .expect("open");
    assert_eq!(menu.at, (120.0, 80.0), "it opens at the press");
    let main = app.ui_state.main_window_id.expect("main window");
    assert!(!app.layout_row_menu_overlay(main).is_empty(), "it paints");
    let rows = app.row_menu_entries();
    assert_eq!(
        labels(&rows),
        [
            "Rename…",
            "-",
            "Set Core from Selection",
            "Add Selected Parts",
            "Remove Selected Parts",
            "-",
            "Select Members",
            "-",
            "Delete Module",
        ]
    );
    press(&mut app, &rows, "Delete Module");
    assert!(
        app.ui_state.schematic_layout.row_menu.is_none(),
        "it closed"
    );
    assert!(modules(&app).is_empty());
    let project = app.document_state.projects[0].id;
    assert!(app.step_project_tab_history(project, true), "one step");
    assert_eq!(modules(&app).len(), 1);
}

#[test]
fn a_net_class_s_drawing_policy_sets_the_class_row_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    app.document_state.projects[0]
        .data
        .net_classes
        .push(NetClass {
            name: "PWR".into(),
            ..NetClass::default()
        });
    right_press(&mut app, RowMenuTarget::NetClass("PWR".into()));
    assert_eq!(labels(&app.row_menu_entries()), ["Drawing Policy"]);
    let i18n = signex_i18n::I18n::en_us_ref();
    let rows = super::class_policy_entries(i18n, "PWR");
    assert_eq!(
        labels(&rows),
        ["Direct", "Label", "Power", "Port", "-", "Use default"]
    );
    press(&mut app, &rows, "Power");
    assert!(app.ui_state.schematic_layout.row_menu.is_none());
    let rules = layout_rules(&app).expect("set");
    assert_eq!(
        rules.net_policies.classes.get("PWR"),
        Some(&NetPolicy::Power)
    );
    right_press(&mut app, RowMenuTarget::NetClass("PWR".into()));
    press(&mut app, &rows, "Use default");
    assert_eq!(
        layout_rules(&app),
        None,
        "the class follows the default again"
    );
    assert!(app.undo_project_rules(), "Use default is one step");
    assert!(app.undo_project_rules(), "Power is one step");
    assert_eq!(layout_rules(&app), None);
}

#[test]
fn a_finding_s_menu_offers_its_actions_and_esc_closes_it() {
    let (mut app, _boot) = Signex::new();
    let mut finding = crate::panels::ErcDiagnosticEntry {
        global_index: 4,
        sheet_name: "power".into(),
        sheet_path: "power.snxsch".into(),
        severity: crate::panels::ErcSeverityLite::Warning,
        rule_label: "Part in a sheet keepout".into(),
        rule_kind: Some(signex_erc::RuleKind::SheetKeepout),
        message: "Part 'J3' lies in keepout 'Logo area'".into(),
        world_x: 10.0,
        world_y: 10.0,
        shown_y: 10.0,
        select: None,
        locatable: true,
        net: None,
        rule_id: "builtin::sheet_keepout".into(),
        waiver_key: None,
    };
    right_press(&mut app, RowMenuTarget::ErcFinding(4));
    // The panel's rows as a run left them (the press rebuilt the context).
    app.document_view.panel_ctx.erc_diagnostics = vec![finding.clone()];
    assert_eq!(
        labels(&app.row_menu_entries()),
        ["Show", "Edit Sheet Rules…"]
    );
    finding.rule_kind = Some(signex_erc::RuleKind::UnusedPin);
    app.document_view.panel_ctx.erc_diagnostics = vec![finding];
    assert_eq!(labels(&app.row_menu_entries()), ["Show", "Add No-Connect"]);
    let esc = app.layout_row_menu_escape().expect("an Esc rung");
    assert!(matches!(
        &esc,
        Message::Erc(ErcMsg::Layout(
            crate::app::schematic_layout::LayoutRulesMsg::RowMenuDismissed
        ))
    ));
    let _ = app.update(esc);
    assert!(app.ui_state.schematic_layout.row_menu.is_none());
    assert!(app.layout_row_menu_escape().is_none());
}
