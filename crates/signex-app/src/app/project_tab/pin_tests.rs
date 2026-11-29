//! Pinning the Project tab (mockup row 5, #2697): Pin Tab moves it first and
//! it stays first through a drag; Unpin Tab leaves it where it is; a pinned
//! tab closed and reopened comes back first.

use std::path::PathBuf;

use super::pin::keep_pinned_first;
use crate::app::{ProjectId, Signex, TabContextAction, TabInfo, TabKind};
use crate::tab_bar::TabMessage;

fn sheet(name: &str) -> TabInfo {
    TabInfo {
        title: name.to_string(),
        path: PathBuf::from(name),
        project_id: None,
        kind: TabKind::Schematic,
    }
}

fn project_tab(id: ProjectId) -> TabInfo {
    TabInfo {
        title: "proj — Project".to_string(),
        path: PathBuf::from("/w/proj/proj.snxprj"),
        project_id: Some(id),
        kind: TabKind::Project(id),
    }
}

fn titles(tabs: &[TabInfo]) -> Vec<&str> {
    tabs.iter().map(|tab| tab.title.as_str()).collect()
}

/// An app whose strip is `a`, `b`, then the project's Project tab, with `b`
/// active.
fn app_with_project_tab_last() -> (Signex, ProjectId) {
    let (mut app, _boot) = Signex::new();
    let id = ProjectId::test_id(1);
    app.document_state.tabs = vec![sheet("a"), sheet("b"), project_tab(id)];
    app.document_view.project_tabs.entry(id).or_default();
    app.document_state.active_tab = 1;
    (app, id)
}

#[test]
fn pinned_tabs_move_first_in_order_and_the_active_tab_follows() {
    let pinned = |tab: &TabInfo| tab.title == "c" || tab.title == "d";
    let mut tabs = vec![sheet("a"), sheet("d"), sheet("b"), sheet("c")];
    let active = keep_pinned_first(&mut tabs, 2, pinned);
    assert_eq!(titles(&tabs), ["d", "c", "a", "b"]);
    assert_eq!(tabs[active].title, "b", "the active tab is the same tab");
    // Already in order: nothing moves.
    let active = keep_pinned_first(&mut tabs, 1, pinned);
    assert_eq!(titles(&tabs), ["d", "c", "a", "b"]);
    assert_eq!(active, 1);
}

#[test]
fn pin_tab_moves_the_project_tab_first_and_keeps_the_active_document() {
    let (mut app, id) = app_with_project_tab_last();
    let _ = app.handle_tab_context_action(TabContextAction::TogglePin(2));
    assert!(app.document_view.project_tabs[&id].pinned);
    assert_eq!(
        titles(&app.document_state.tabs),
        ["proj — Project", "a", "b"]
    );
    let active = &app.document_state.tabs[app.document_state.active_tab];
    assert_eq!(active.title, "b");
    assert!(app.is_pinned_tab(&app.document_state.tabs[0]));
}

#[test]
fn unpin_tab_leaves_the_project_tab_where_it_is() {
    let (mut app, id) = app_with_project_tab_last();
    let _ = app.handle_tab_context_action(TabContextAction::TogglePin(2));
    let _ = app.handle_tab_context_action(TabContextAction::TogglePin(0));
    assert!(!app.document_view.project_tabs[&id].pinned);
    assert_eq!(
        titles(&app.document_state.tabs),
        ["proj — Project", "a", "b"]
    );
}

#[test]
fn only_a_project_tab_pins() {
    let (mut app, id) = app_with_project_tab_last();
    let _ = app.handle_tab_context_action(TabContextAction::TogglePin(0));
    assert!(!app.document_view.project_tabs[&id].pinned);
    assert_eq!(
        titles(&app.document_state.tabs),
        ["a", "b", "proj — Project"]
    );
}

/// A footprint editor tab with its editor, a tab whose activation needs no
/// file.
fn push_footprint_tab(app: &mut Signex, name: &str) {
    use signex_library::{Footprint, FootprintFile};
    let path = PathBuf::from(name);
    app.document_state.tabs.push(TabInfo {
        title: name.to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    let file = FootprintFile::from_footprint(Footprint::empty("fp"));
    app.document_state
        .footprint_editors
        .insert(path.clone(), crate::app::FootprintDocument::new(path, file));
}

/// The pin outlives the tab: a pinned Project tab closed and opened again
/// comes back first, active.
#[test]
fn a_pinned_project_tab_closed_and_reopened_comes_back_first() {
    let mut app = crate::app::handlers::menu::export::tests::app_workspace("/w/pin", &[]);
    let id = app.document_state.projects[0].id;
    push_footprint_tab(&mut app, "a.snxfpt");
    push_footprint_tab(&mut app, "b.snxfpt");
    app.document_state.active_tab = 0;
    app.open_project_tab(0);
    assert_eq!(app.document_state.active_tab, 2);
    let _ = app.handle_tab_context_action(TabContextAction::TogglePin(2));
    assert_eq!(app.document_state.tabs[0].kind.as_project(), Some(id));
    let _ = app.handle_tab_context_action(TabContextAction::Close(0));
    assert!(
        app.document_state
            .tabs
            .iter()
            .all(|t| t.kind.as_project().is_none())
    );
    app.document_state.active_tab = 1;
    app.open_project_tab(0);
    assert_eq!(app.document_state.tabs[0].kind.as_project(), Some(id));
    assert_eq!(app.document_state.active_tab, 0);
    assert_eq!(app.document_state.tabs.len(), 3);
}

/// A tab dragged before the pinned tab lands after it, and the pinned tab
/// dragged right goes back first.
#[test]
fn a_drag_cannot_move_a_tab_before_the_pinned_tab() {
    let (mut app, _id) = app_with_project_tab_last();
    let _ = app.handle_tab_context_action(TabContextAction::TogglePin(2));
    let window_id = app.ui_state.main_window_id.expect("main window");
    let drag = |app: &mut Signex, from: usize, to: usize| {
        app.ui_state.tab_dragging = Some((from, 0.0, 0.0));
        let _ = app.handle_document_tab_message(window_id, TabMessage::Select(to));
    };
    drag(&mut app, 2, 0);
    assert_eq!(
        titles(&app.document_state.tabs),
        ["proj — Project", "b", "a"]
    );
    drag(&mut app, 0, 2);
    assert_eq!(
        titles(&app.document_state.tabs),
        ["proj — Project", "b", "a"]
    );
}
