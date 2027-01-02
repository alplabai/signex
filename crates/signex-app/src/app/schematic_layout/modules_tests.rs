//! #3666, mockup row m234: the Modules panel's actions edit the project's
//! modules through the commands' path, one undo step each. A part added to
//! another module moves, with a line in Messages; Select Members selects
//! the module's parts on the sheet in view.

use std::collections::BTreeSet;

use super::ModulesMsg;
use super::fixture_tests::{command, modules, select_parts, sheet_app, sheet_path};
use crate::app::{EditMsg, Message, Signex};
use crate::test_scope::OwnLines;

fn send(app: &mut Signex, msg: ModulesMsg) {
    let _ = app.update(Message::Edit(EditMsg::Modules(msg)));
}

fn undo(app: &mut Signex) -> bool {
    let id = app.document_state.projects[0].id;
    app.step_project_tab_history(id, true)
}

#[test]
fn a_module_from_the_selection_is_the_command_s_module_and_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    select_parts(&mut app, &["U1", "R1"]);
    send(&mut app, ModulesMsg::NewFromSelectionRequested);
    let made = modules(&app);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].title, "Module 1");
    assert_eq!(made[0].members, ["U1", "R1"]);
    assert_eq!(
        made[0].core.as_deref(),
        Some("U1"),
        "the first of equal pins"
    );
    let state = &app.ui_state.schematic_layout.modules;
    assert_eq!(
        state.rename,
        Some((made[0].id.clone(), "Module 1".to_string())),
        "the title is typed in place"
    );

    let other = tempfile::tempdir().unwrap();
    let mut command_app = sheet_app(&other);
    let _ = command(
        &mut command_app,
        "create_module",
        &["title=Module 1", "members=U1,R1", "core=U1"],
    );
    assert_eq!(made, modules(&command_app));

    assert!(undo(&mut app), "one step");
    assert!(modules(&app).is_empty());
    assert!(!undo(&mut app), "and only one");
}

#[test]
fn panel_actions_are_one_undo_step_each() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    select_parts(&mut app, &["U1", "R1", "C1"]);
    send(&mut app, ModulesMsg::NewFromSelectionRequested);
    let id = modules(&app)[0].id.clone();
    send(&mut app, ModulesMsg::RenameEdited("Buck 1".into()));
    send(&mut app, ModulesMsg::RenameCommitted);
    assert_eq!(modules(&app)[0].title, "Buck 1");
    send(
        &mut app,
        ModulesMsg::MemberMadeCore {
            module: id.clone(),
            part: "C1".into(),
        },
    );
    assert_eq!(modules(&app)[0].core.as_deref(), Some("C1"));
    select_parts(&mut app, &["R1"]);
    send(&mut app, ModulesMsg::SelectedRemovedFrom(id.clone()));
    assert_eq!(modules(&app)[0].members, ["U1", "C1"]);
    send(&mut app, ModulesMsg::DeleteRequested(id));
    assert!(modules(&app).is_empty());
    // Delete, remove, make core, rename, create: five steps back.
    for step in ["delete", "remove", "core", "rename"] {
        assert!(undo(&mut app), "{step}");
        assert_eq!(modules(&app).len(), 1, "{step}");
    }
    assert_eq!(modules(&app)[0].title, "Module 1");
    assert!(undo(&mut app), "create");
    assert!(modules(&app).is_empty());
}

#[test]
fn a_part_added_to_another_module_moves_with_a_line_in_messages() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    select_parts(&mut app, &["C1"]);
    send(&mut app, ModulesMsg::NewFromSelectionRequested);
    send(&mut app, ModulesMsg::RenameEdited("Filter3666".into()));
    send(&mut app, ModulesMsg::RenameCommitted);
    select_parts(&mut app, &["U1"]);
    send(&mut app, ModulesMsg::NewFromSelectionRequested);
    send(&mut app, ModulesMsg::RenameEdited("Buck3666".into()));
    send(&mut app, ModulesMsg::RenameCommitted);
    let buck = modules(&app)[1].id.clone();
    select_parts(&mut app, &["C1"]);
    // The move is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    send(&mut app, ModulesMsg::SelectedAddedTo(buck));
    let after = modules(&app);
    assert!(after[0].members.is_empty());
    assert_eq!(after[1].members, ["U1", "C1"]);
    let said = caught
        .lines()
        .iter()
        .any(|entry| entry.message == "C1 moved from module Filter3666 to module Buck3666.");
    assert!(said, "the move is said in Messages");
}

#[test]
fn select_members_selects_the_module_s_parts() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    select_parts(&mut app, &["U1", "C1"]);
    send(&mut app, ModulesMsg::NewFromSelectionRequested);
    let id = modules(&app)[0].id.clone();
    app.replace_selection(Vec::new());
    send(&mut app, ModulesMsg::MembersSelected(id));
    let path = sheet_path(&app);
    let sheet = app.document_state.engines[&path].document();
    let selected: BTreeSet<String> = app
        .interaction_state
        .active_canvas()
        .selected
        .iter()
        .filter_map(|item| sheet.symbols.iter().find(|s| s.uuid == item.uuid))
        .map(|s| s.reference.clone())
        .collect();
    assert_eq!(selected, BTreeSet::from(["U1".into(), "C1".into()]));
}

#[test]
fn the_panel_lists_the_modules_and_the_parts_in_none() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let _ = app.show_panel(crate::panels::PanelKind::Modules);
    select_parts(&mut app, &["U1", "R1"]);
    send(&mut app, ModulesMsg::NewFromSelectionRequested);
    app.refresh_panel_ctx();
    let view = &app.document_view.panel_ctx.modules;
    assert!(view.has_project);
    assert_eq!(view.rows.len(), 1);
    assert_eq!(view.unassigned, 1, "C1 is in no module");
    send(&mut app, ModulesMsg::FindEdited("zzz".into()));
    app.refresh_panel_ctx();
    assert!(app.document_view.panel_ctx.modules.rows.is_empty());
}
