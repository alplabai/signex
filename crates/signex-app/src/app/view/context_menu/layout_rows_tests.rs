//! #3666, mockup rows m232-m234: the canvas menu's Drawing Policy, Module
//! and Sheet Rules flyouts show on a sheet of a project, and each row runs
//! the same edit as the page or panel row it stands for.

use signex_types::project::NetPolicy;
use signex_widgets::active_bar_dropdown::DropdownEntry;

use super::layout_rows::{drawing_policy_entries, module_entries, sheet_rules_entries};
use crate::app::schematic_layout::fixture_tests::{
    NET, layout_rules, modules, select_label, select_parts, sheet_app, sheet_path,
};
use crate::app::{Message, Signex, Tool};

fn labels(rows: &[DropdownEntry<Message>]) -> Vec<String> {
    rows.iter()
        .map(|row| match row {
            DropdownEntry::Item(item) => item.label.clone(),
            _ => "-".to_string(),
        })
        .collect()
}

/// Press the row labelled `label`.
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

fn window(app: &Signex) -> iced::window::Id {
    app.ui_state.main_window_id.expect("the main window")
}

#[test]
fn the_flyouts_show_on_a_sheet_of_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let facts = app.layout_menu_facts(window(&app));
    assert!(facts.sheet_rules);
    assert!(!facts.module && !facts.drawing_policy, "nothing selected");
    select_parts(&mut app, &["U1"]);
    assert!(app.layout_menu_facts(window(&app)).module);
    select_label(&mut app);
    assert!(app.layout_menu_facts(window(&app)).drawing_policy);
    assert_eq!(
        app.policy_net_of_selection(window(&app)).as_deref(),
        Some(NET)
    );
}

#[test]
fn drawing_policy_rows_set_the_net_s_policy() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let i18n = signex_i18n::I18n::en_us_ref();
    let rows = drawing_policy_entries(i18n, NET);
    assert_eq!(
        labels(&rows),
        [
            "Direct",
            "Label",
            "Power",
            "Port",
            "-",
            "Use net class",
            "Use default",
            "-",
            "Edit Drawing Policy…",
        ]
    );
    press(&mut app, &rows, "Power");
    let rules = layout_rules(&app).expect("set");
    assert_eq!(rules.net_policies.nets.get(NET), Some(&NetPolicy::Power));
    press(&mut app, &rows, "Edit Drawing Policy…");
    assert!(app.ui_state.erc_dialog_open);
}

#[test]
fn module_rows_add_remove_and_make_modules() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let i18n = signex_i18n::I18n::en_us_ref();
    select_parts(&mut app, &["U1"]);
    let (listed, in_a_module) = app.module_menu_rows(window(&app));
    let rows = module_entries(i18n, &listed, in_a_module);
    assert_eq!(
        labels(&rows),
        ["Remove from Module", "New Module from Selection"]
    );
    press(&mut app, &rows, "New Module from Selection");
    assert_eq!(modules(&app).len(), 1);
    select_parts(&mut app, &["R1"]);
    let (listed, in_a_module) = app.module_menu_rows(window(&app));
    assert!(!in_a_module);
    let rows = module_entries(i18n, &listed, in_a_module);
    press(&mut app, &rows, "Add to Module 1");
    assert_eq!(modules(&app)[0].members, ["U1", "R1"]);
    let (listed, in_a_module) = app.module_menu_rows(window(&app));
    assert!(in_a_module);
    let rows = module_entries(i18n, &listed, in_a_module);
    press(&mut app, &rows, "Remove from Module");
    assert_eq!(modules(&app)[0].members, ["U1"]);
}

#[test]
fn sheet_rules_rows_draw_a_keepout_and_open_the_sheet_s_rule() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let i18n = signex_i18n::I18n::en_us_ref();
    let rows = sheet_rules_entries(i18n, sheet_path(&app));
    assert_eq!(labels(&rows), ["Draw Keepout", "Edit Sheet Rules…"]);
    press(&mut app, &rows, "Draw Keepout");
    assert_eq!(app.interaction_state.current_tool, Tool::SheetKeepout);
    press(&mut app, &rows, "Edit Sheet Rules…");
    let page = app.ui_state.schematic_layout.page.as_ref().expect("page");
    assert_eq!(
        page.section,
        crate::app::schematic_layout::LayoutSection::SheetRules
    );
}
