//! The workspace snapshot (#3069), driven through `Signex::update`: save,
//! change, restore gives the same workspace, also after a document closed in
//! between.

use std::path::Path;

use signex_library::{Footprint, FootprintFile};

use crate::app::command::CommandArgs;
use crate::app::command::bridge::core_to_message;
use crate::app::{
    ContextMenuMsg, FootprintDocument, Message, Signex, TabContextAction, TabInfo, TabKind,
    TileLayout,
};
use crate::dock::{DockMessage, FloatingPanel, PanelPosition};
use crate::keymap::AppCommandId;
use crate::panels::PanelKind;
use crate::tab_bar::TabMessage;
use crate::test_scope::TestScope;
use crate::workspace_layouts::snapshot::restored_tab_order;
use crate::workspace_layouts::{TabKey, WorkspaceLayoutMsg, WorkspaceSnapshot};

fn push_tab(app: &mut Signex, name: &str) {
    let path = Path::new(name).to_path_buf();
    app.document_state.tabs.push(TabInfo {
        title: name.to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    let file = FootprintFile::from_footprint(Footprint::empty("fp"));
    app.document_state
        .footprint_editors
        .insert(path.clone(), FootprintDocument::new(path, file));
}

/// Footprint tabs a, b, c with b in front, and a dock of three regions,
/// booted under its own scope: the boot reads the dock layout and the saved
/// snapshot from prefs, which another test may have written (#4133).
fn arranged_app() -> (TestScope, Signex) {
    let scope = TestScope::begin();
    let (mut app, _boot) = Signex::new();
    for name in ["a.snxfpt", "b.snxfpt", "c.snxfpt"] {
        push_tab(&mut app, name);
    }
    app.document_state.active_tab = 1;
    let dock = &mut app.document_view.dock;
    dock.add_panel(PanelPosition::Left, PanelKind::Projects);
    dock.add_panel(PanelPosition::Left, PanelKind::Components);
    dock.add_panel(PanelPosition::Right, PanelKind::Properties);
    dock.add_panel(PanelPosition::Bottom, PanelKind::Messages);
    dock.update(DockMessage::SelectTab(PanelPosition::Left, 0));
    dock.set_preferred_width(PanelPosition::Left, 280.0);
    dock.set_preferred_width(PanelPosition::Right, 320.0);
    app.ui_state.bottom_height = 180.0;
    // A first update gives the footprint editor its first-run panels.
    let _ = app.finish_update();
    (scope, app)
}

fn send(app: &mut Signex, msg: WorkspaceLayoutMsg) {
    let _ = app.update(msg.into());
}

fn main_tab(app: &mut Signex, msg: TabMessage) {
    let window_id = app.ui_state.main_window_id.expect("main window");
    let _ = app.update(Message::Tab { window_id, msg });
}

fn tab_names(app: &Signex) -> Vec<String> {
    app.document_state
        .tabs
        .iter()
        .map(|tab| tab.path.display().to_string())
        .collect()
}

fn active_name(app: &Signex) -> String {
    let docs = &app.document_state;
    docs.tabs[docs.active_tab].path.display().to_string()
}

fn saved(app: &Signex) -> WorkspaceSnapshot {
    app.ui_state
        .workspace_layouts
        .snapshot
        .clone()
        .expect("a saved snapshot")
}

/// Change every part of the workspace a snapshot holds.
fn change_everything(app: &mut Signex) {
    let dock = &mut app.document_view.dock;
    dock.update(DockMessage::ToggleCollapse(PanelPosition::Left));
    dock.close_panel(PanelKind::Properties);
    dock.add_panel(PanelPosition::Right, PanelKind::Navigator);
    dock.add_panel(PanelPosition::Bottom, PanelKind::CommandLog);
    dock.set_preferred_width(PanelPosition::Left, 400.0);
    dock.floating.push(FloatingPanel {
        kind: PanelKind::Filter,
        x: 10.0,
        y: 20.0,
        width: 200.0,
        height: 150.0,
        dragging: false,
    });
    app.document_view
        .dock
        .set_preferred_width(PanelPosition::Right, 260.0);
    app.ui_state.bottom_height = 90.0;
    app.ui_state.document_tiling = Some(TileLayout::SideBySide);
    // Drag c to the front of the strip, then bring it to the front.
    app.ui_state.tab_dragging = Some((2, 0.0, 0.0));
    main_tab(app, TabMessage::Select(0));
    main_tab(app, TabMessage::Select(0));
}

#[test]
fn save_change_restore_gives_the_same_workspace() {
    let (_scope, mut app) = arranged_app();
    send(&mut app, WorkspaceLayoutMsg::SnapshotSaveRequested);
    let before = saved(&app);

    change_everything(&mut app);
    assert_eq!(tab_names(&app), ["c.snxfpt", "a.snxfpt", "b.snxfpt"]);
    assert_eq!(active_name(&app), "c.snxfpt");
    assert!(
        app.capture_workspace_snapshot() != before,
        "the change took"
    );

    send(&mut app, WorkspaceLayoutMsg::SnapshotRestoreRequested);
    let after = app.capture_workspace_snapshot();
    assert!(after == before, "{after:?}\n!=\n{before:?}");
    assert_eq!(tab_names(&app), ["a.snxfpt", "b.snxfpt", "c.snxfpt"]);
    assert_eq!(active_name(&app), "b.snxfpt");
    assert_eq!(
        app.document_view.dock.panel_kinds(PanelPosition::Right),
        [PanelKind::Properties]
    );
    assert!(app.document_view.dock.floating.is_empty());
}

#[test]
fn a_document_closed_in_between_is_skipped_and_the_rest_is_restored() {
    let (_scope, mut app) = arranged_app();
    send(&mut app, WorkspaceLayoutMsg::SnapshotSaveRequested);
    let before = saved(&app);

    change_everything(&mut app);
    // Close a (now second in the strip).
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::TabAction(
        TabContextAction::Close(1),
    )));
    assert_eq!(tab_names(&app), ["c.snxfpt", "b.snxfpt"]);

    send(&mut app, WorkspaceLayoutMsg::SnapshotRestoreRequested);
    let after = app.capture_workspace_snapshot();
    let expected = before.without_closed(&app.open_tab_keys());
    assert!(after == expected, "{after:?}\n!=\n{expected:?}");
    assert_eq!(tab_names(&app), ["b.snxfpt", "c.snxfpt"]);
    assert_eq!(active_name(&app), "b.snxfpt");
}

#[test]
fn a_focused_document_closed_in_between_leaves_the_focus_where_it_is() {
    let (_scope, mut app) = arranged_app();
    send(&mut app, WorkspaceLayoutMsg::SnapshotSaveRequested);
    let before = saved(&app);
    // Close b, the focused one, then bring c to the front.
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::TabAction(
        TabContextAction::Close(1),
    )));
    main_tab(&mut app, TabMessage::Select(1));
    assert_eq!(active_name(&app), "c.snxfpt");

    send(&mut app, WorkspaceLayoutMsg::SnapshotRestoreRequested);
    assert_eq!(tab_names(&app), ["a.snxfpt", "c.snxfpt"]);
    assert_eq!(active_name(&app), "c.snxfpt");
    let after = app.capture_workspace_snapshot();
    let expected = before.without_closed(&app.open_tab_keys());
    assert!(after.dock == expected.dock);
    assert_eq!(after.tabs, expected.tabs);
}

#[test]
fn restoring_twice_gives_the_same_workspace_again() {
    let (_scope, mut app) = arranged_app();
    send(&mut app, WorkspaceLayoutMsg::SnapshotSaveRequested);
    let before = saved(&app);
    change_everything(&mut app);
    send(&mut app, WorkspaceLayoutMsg::SnapshotRestoreRequested);
    change_everything(&mut app);
    send(&mut app, WorkspaceLayoutMsg::SnapshotRestoreRequested);
    assert!(app.capture_workspace_snapshot() == before);
}

#[test]
fn restore_without_a_saved_snapshot_changes_nothing() {
    let (_scope, mut app) = arranged_app();
    let before = app.capture_workspace_snapshot();
    send(&mut app, WorkspaceLayoutMsg::SnapshotRestoreRequested);
    assert!(app.capture_workspace_snapshot() == before);
    assert!(app.ui_state.workspace_layouts.snapshot.is_none());
}

#[test]
fn a_snapshot_never_keeps_a_gesture_in_progress() {
    let (_scope, mut app) = arranged_app();
    app.document_view.dock.tab_drag = Some((PanelPosition::Left, 0));
    app.document_view.dock.hovered_tab = Some((PanelPosition::Left, 1));
    let snapshot = app.capture_workspace_snapshot();
    assert!(snapshot.dock.tab_drag.is_none());
    assert!(snapshot.dock.hovered_tab.is_none());
}

#[test]
fn the_two_commands_save_and_restore() {
    let (_scope, mut app) = arranged_app();
    let run = |app: &mut Signex, id: &str| {
        let command = AppCommandId::new(id).expect("a catalog id");
        let msg = core_to_message(&command, &CommandArgs::none()).expect("a bridged command");
        let _ = app.update(msg);
    };
    run(&mut app, "keep_workspace_snapshot");
    let before = saved(&app);
    change_everything(&mut app);
    run(&mut app, "restore_workspace_snapshot");
    assert!(app.capture_workspace_snapshot() == before);
}

fn key(app: &Signex, index: usize) -> TabKey {
    TabKey::of(&app.document_state.tabs[index])
}

#[test]
fn tabs_opened_since_go_after_the_saved_ones_in_their_own_order() {
    let (mut app, _boot) = Signex::new();
    for name in ["a", "b", "c", "d", "e"] {
        push_tab(&mut app, name);
    }
    let (a, b, c, d, e) = (
        key(&app, 0),
        key(&app, 1),
        key(&app, 2),
        key(&app, 3),
        key(&app, 4),
    );
    let current = [d.clone(), a.clone(), e.clone(), c.clone()];
    // Saved b, c, a; b closed since, d and e opened since.
    let order = restored_tab_order(&current, &[b, c, a]);
    assert_eq!(order, [3, 1, 0, 2]);
}

fn open_panel_window(app: &mut Signex, kind: PanelKind) -> iced::window::Id {
    let id = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(id, crate::app::state::WindowKind::DetachedPanel(kind));
    id
}

#[test]
fn a_panel_in_its_own_window_at_save_and_docked_since_stays_docked() {
    let (_scope, mut app) = arranged_app();
    // Out of the dock (the editors' first-run panels may hold it) and into
    // a window of its own.
    app.document_view.dock.close_panel(PanelKind::Navigator);
    let window = open_panel_window(&mut app, PanelKind::Navigator);
    send(&mut app, WorkspaceLayoutMsg::SnapshotSaveRequested);
    assert_eq!(saved(&app).detached, [PanelKind::Navigator]);

    // Dock it back: its window closes and it joins the right dock.
    app.ui_state.windows.remove(&window);
    app.document_view
        .dock
        .add_panel(PanelPosition::Right, PanelKind::Navigator);

    send(&mut app, WorkspaceLayoutMsg::SnapshotRestoreRequested);
    assert!(app.is_panel_open(PanelKind::Navigator), "not closed");
    assert_eq!(
        app.document_view.dock.panel_kinds(PanelPosition::Right),
        [PanelKind::Properties, PanelKind::Navigator]
    );
}

#[test]
fn a_panel_docked_at_save_and_in_its_own_window_since_stays_there() {
    let (_scope, mut app) = arranged_app();
    send(&mut app, WorkspaceLayoutMsg::SnapshotSaveRequested);
    assert!(saved(&app).detached.is_empty());

    app.document_view.dock.close_panel(PanelKind::Messages);
    let window = open_panel_window(&mut app, PanelKind::Messages);

    send(&mut app, WorkspaceLayoutMsg::SnapshotRestoreRequested);
    assert!(app.document_view.dock.locate(PanelKind::Messages).is_none());
    assert!(app.ui_state.windows.contains_key(&window));
    assert!(app.is_panel_open(PanelKind::Messages));
    assert_eq!(
        app.document_view.dock.panel_kinds(PanelPosition::Left),
        saved(&app).dock.panel_kinds(PanelPosition::Left),
        "the rest of the dock is restored"
    );
}
