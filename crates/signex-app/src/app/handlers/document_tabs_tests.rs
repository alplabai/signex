//! The document tab menu's new rows (mockup row 5) and the "+N" overflow menu, driven
//! through `Signex::update`: Close Tabs to the Right, Copy Path, Reveal in
//! Projects, a pick from the hidden-tabs menu and the Find a tab field.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_library::{Footprint, FootprintFile};
use signex_widgets::tree_view::{TreeIcon, TreeKey, TreeNode, get_node, resolve_path};

use crate::app::document_read::Finished;
use crate::app::{
    CaseFold, ContextMenuMsg, FootprintDocument, LoadedProject, Message, ProjectId, Signex,
    TabContextAction, TabInfo, TabKind,
};
use crate::persist::ContentHash;
use crate::tab_bar::TabMessage;

fn push_tab(app: &mut Signex, path: &Path) {
    app.document_state.tabs.push(TabInfo {
        title: path.display().to_string(),
        path: path.to_path_buf(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.to_path_buf()),
    });
    let file = FootprintFile::from_footprint(Footprint::empty("fp"));
    app.document_state.footprint_editors.insert(
        path.to_path_buf(),
        FootprintDocument::new(path.to_path_buf(), file),
    );
}

/// An app with footprint tabs `names`, the tab at `active` active.
fn app_with_tabs(names: &[&str], active: usize) -> Signex {
    let (mut app, _boot) = Signex::new();
    for name in names {
        push_tab(&mut app, Path::new(name));
    }
    app.document_state.active_tab = active;
    app
}

fn tab_names(app: &Signex) -> Vec<String> {
    app.document_state
        .tabs
        .iter()
        .map(|tab| tab.path.display().to_string())
        .collect()
}

fn tab_action(app: &mut Signex, action: TabContextAction) -> iced::Task<Message> {
    app.update(Message::ContextMenu(ContextMenuMsg::TabAction(action)))
}

fn main_tab_message(app: &mut Signex, msg: TabMessage) {
    let window_id = app.ui_state.main_window_id.expect("main window");
    let _ = app.update(Message::Tab { window_id, msg });
}

// ─── Close Tabs to the Right ──────────────────────────────────────

#[test]
fn close_tabs_to_the_right_closes_only_the_tabs_after_the_clicked_one() {
    let mut app = app_with_tabs(&["a.snxfpt", "b.snxfpt", "c.snxfpt", "d.snxfpt"], 0);
    let _ = tab_action(&mut app, TabContextAction::CloseToTheRight(1));
    assert_eq!(tab_names(&app), ["a.snxfpt", "b.snxfpt"]);
    assert_eq!(
        app.document_state.active_tab, 0,
        "the active tab a stays active"
    );
    assert!(app.interaction_state.tab_context_menu.is_none());
}

#[test]
fn close_tabs_to_the_right_of_the_last_tab_closes_nothing() {
    let mut app = app_with_tabs(&["a.snxfpt", "b.snxfpt", "c.snxfpt"], 2);
    let _ = tab_action(&mut app, TabContextAction::CloseToTheRight(2));
    assert_eq!(tab_names(&app), ["a.snxfpt", "b.snxfpt", "c.snxfpt"]);
    assert_eq!(app.document_state.active_tab, 2);
}

#[test]
fn closing_the_active_tab_to_the_right_leaves_a_valid_active_tab() {
    let mut app = app_with_tabs(&["a.snxfpt", "b.snxfpt", "c.snxfpt", "d.snxfpt"], 3);
    let _ = tab_action(&mut app, TabContextAction::CloseToTheRight(0));
    assert_eq!(tab_names(&app), ["a.snxfpt"]);
    assert_eq!(app.document_state.active_tab, 0);
}

#[test]
fn close_tabs_to_the_right_parks_a_dirty_tab_and_drops_a_clean_one() {
    let mut app = app_with_tabs(&["a.snxfpt", "b.snxfpt", "c.snxfpt"], 0);
    let dirty = PathBuf::from("b.snxfpt");
    app.document_state
        .footprint_editors
        .get_mut(&dirty)
        .expect("editor b")
        .set_dirty(true);
    let _ = tab_action(&mut app, TabContextAction::CloseToTheRight(0));
    assert_eq!(tab_names(&app), ["a.snxfpt"]);
    assert!(
        app.document_state.footprint_editors.contains_key(&dirty),
        "the dirty draft is parked, not dropped"
    );
    assert!(app.document_state.is_document_dirty(&dirty));
    assert!(
        !app.document_state
            .footprint_editors
            .contains_key(Path::new("c.snxfpt")),
        "a clean tab's editor goes with it"
    );
}

/// A loose sheet in the active tab, with the records its file left: the disk
/// baseline, a failed save, its designator note, and a History restore still
/// running (the claim's generation).
fn sheet_with_records(dirty: bool) -> (Signex, PathBuf, u64) {
    let (mut app, _boot) = Signex::new();
    let path = PathBuf::from("/w/closing/a.snxsch");
    app.open_schematic_tab(path.clone(), "a".into(), Default::default());
    let docs = &mut app.document_state;
    let on_disk = ContentHash::of(b"a");
    docs.document_saves.set_baseline(path.clone(), on_disk);
    (docs.document_saves).record_failure(path.clone(), "disk full".into());
    docs.instance_note_scopes.insert(path.clone());
    let restore = docs.pending_restores.begin(path.clone());
    if dirty {
        docs.mark_document_dirty(&path);
    }
    (app, path, restore.expect("no other restore runs"))
}

#[test]
fn closing_a_clean_sheet_forgets_it_but_keeps_the_running_restores_claim() {
    let (mut app, path, restore) = sheet_with_records(false);
    let _ = app.close_tab_parking_dirty(app.document_state.active_tab);
    let docs = &mut app.document_state;
    assert!(!docs.engines.contains_key(&path));
    assert_ne!(docs.active_path.as_ref(), Some(&path));
    assert_eq!(docs.document_saves.baseline(&path), None);
    assert_eq!(docs.document_saves.failure(&path), None);
    assert!(!docs.instance_note_scopes.contains(&path));
    let ended = docs.pending_restores.finish_claim(&path, restore);
    assert_eq!(ended, Finished::Cancelled, "claimed, and lands nowhere");
}

#[test]
fn closing_an_unsaved_sheet_parks_it_with_what_its_next_save_compares() {
    let (mut app, path, restore) = sheet_with_records(true);
    let _ = app.close_tab_parking_dirty(app.document_state.active_tab);
    let docs = &mut app.document_state;
    assert!(docs.engines.contains_key(&path), "parked, not dropped");
    assert!(docs.is_document_dirty(&path));
    assert_ne!(docs.active_path.as_ref(), Some(&path));
    let on_disk = Some(ContentHash::of(b"a"));
    assert_eq!(docs.document_saves.baseline(&path), on_disk);
    assert_eq!(docs.document_saves.failure(&path), Some("disk full"));
    let ended = docs.pending_restores.finish_claim(&path, restore);
    assert_eq!(ended, Finished::Cancelled, "claimed, and lands nowhere");
}

/// An undocked tab lives in its own window, off the main strip: Close Tabs
/// to the Right on the strip leaves it open, and with nothing else after
/// the clicked tab the row has nothing to close.
#[test]
fn close_tabs_to_the_right_leaves_an_undocked_tab_open() {
    let mut app = app_with_tabs(&["a.snxfpt", "b.snxfpt", "c.snxfpt"], 0);
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        crate::app::state::WindowKind::UndockedTab {
            path: PathBuf::from("c.snxfpt"),
            title: "c".to_string(),
        },
    );
    assert!(
        app.strip_tabs_right_of(1).is_empty(),
        "no strip tab after b: the row greys"
    );
    assert_eq!(app.strip_tabs_right_of(0), [1]);
    let _ = tab_action(&mut app, TabContextAction::CloseToTheRight(1));
    assert_eq!(tab_names(&app), ["a.snxfpt", "b.snxfpt", "c.snxfpt"]);
    assert!(
        app.ui_state.windows.contains_key(&window),
        "c's window stays open"
    );
    let _ = tab_action(&mut app, TabContextAction::CloseToTheRight(0));
    assert_eq!(tab_names(&app), ["a.snxfpt", "c.snxfpt"]);
}

/// The menu of an undocked tab's own one-tab strip carries the tab's global
/// index, but its window holds only that tab: Close Tabs to the Right there
/// greys and never reaches the main window's tabs.
#[test]
fn close_tabs_to_the_right_from_an_undocked_tab_closes_nothing() {
    let mut app = app_with_tabs(&["a.snxfpt", "b.snxfpt", "c.snxfpt"], 1);
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        crate::app::state::WindowKind::UndockedTab {
            path: PathBuf::from("a.snxfpt"),
            title: "a".to_string(),
        },
    );
    assert!(
        app.strip_tabs_right_of(0).is_empty(),
        "a's own window has no tab after a: the row greys"
    );
    let _ = tab_action(&mut app, TabContextAction::CloseToTheRight(0));
    assert_eq!(tab_names(&app), ["a.snxfpt", "b.snxfpt", "c.snxfpt"]);
    assert!(
        app.ui_state.windows.contains_key(&window),
        "a's window stays open"
    );
}

// ─── Copy Path ────────────────────────────────────────────────────

/// The clipboard text is the tab's file path as displayed.
#[test]
fn copy_path_text_is_the_tabs_file_path() {
    let mut app = app_with_tabs(&["boards/main.snxfpt"], 0);
    push_tab(&mut app, Path::new(""));
    assert_eq!(
        app.tab_copy_path_text(0).as_deref(),
        Some("boards/main.snxfpt")
    );
    assert_eq!(app.tab_copy_path_text(1), None, "no file, no text");
    assert_eq!(app.tab_copy_path_text(9), None, "out of range");
}

#[test]
fn copy_path_writes_the_clipboard_for_a_file_tab_only() {
    let mut app = app_with_tabs(&["a.snxfpt"], 0);
    // A tab with no file behind it has nothing to copy.
    push_tab(&mut app, Path::new(""));
    let copied = tab_action(&mut app, TabContextAction::CopyPath(0));
    assert!(
        copied.units() > 0,
        "a file tab's path goes to the clipboard"
    );
    assert!(app.interaction_state.tab_context_menu.is_none());
    let nothing = tab_action(&mut app, TabContextAction::CopyPath(1));
    assert_eq!(nothing.units(), 0);
    let out_of_range = tab_action(&mut app, TabContextAction::CopyPath(9));
    assert_eq!(out_of_range.units(), 0);
}

// ─── Reveal in Projects ───────────────────────────────────────────

fn project_at(dir: &str, case_fold: CaseFold) -> LoadedProject {
    LoadedProject {
        id: ProjectId::test_id(1),
        path: Path::new(dir).join("proj.snxprj"),
        data: signex_types::project::ProjectData {
            document_id: None,
            description: None,
            name: "proj".to_string(),
            dir: dir.to_string(),
            schematic_root: None,
            pcb_file: None,
            sheets: Vec::new(),
            variant_definitions: Vec::new(),
            active_variant: None,
            variant_settings: Default::default(),
            libraries: Vec::new(),
            enable_git: false,
            net_classes: Vec::new(),
            rules: None,
            annotation: None,
            schematic_defaults: Default::default(),
            project_defaults: Default::default(),
            agent_journal: Default::default(),
            schematic_design: Default::default(),
            fab_outputs: None,
            router_tool_diameter: None,
            bom_alternates: Vec::new(),
            layout: None,
            lib_symbols: Default::default(),
            extensions: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: HashMap::new(),
        case_fold,
        case_probed: true,
        case_decided: true,
    }
}

/// One project at `/w/proj` whose Source Documents list `a.snxsch` and
/// `b.snxsch`, every folder collapsed, and a tab on `tab`.
fn app_with_project_tree(tab: &str, case_fold: CaseFold) -> Signex {
    let (mut app, _boot) = Signex::new();
    app.document_state.projects = vec![project_at("/w/proj", case_fold)];
    let mut tree = vec![TreeNode::branch(
        "proj",
        TreeIcon::Folder,
        vec![TreeNode::branch(
            "Source Documents",
            TreeIcon::Folder,
            vec![
                TreeNode::leaf("a.snxsch", TreeIcon::SnxSchematic),
                TreeNode::leaf("b.snxsch", TreeIcon::SnxSchematic),
            ],
        )],
    )];
    tree[0].expanded = false;
    tree[0].children[0].expanded = false;
    app.document_view.panel_ctx.project_tree = tree;
    push_tab(&mut app, Path::new(tab));
    app
}

/// The row key a Reveal in Projects task selects, when it sends exactly two
/// messages: "show the Projects panel" and the tree's own Select (a batch
/// fixes no order). Read from the messages: in the iced fork `Task::done`
/// counts no units.
fn revealed_key(task: iced::Task<Message>) -> Option<TreeKey> {
    use crate::panels::{PanelKind, PanelMsg};
    use signex_widgets::tree_view::TreeMsg;
    let sent = crate::persist::run_task::outputs(task);
    let shows_projects = sent.iter().any(|m| {
        matches!(
            m,
            Message::Overlay(crate::app::OverlayMsg::OpenPanel(PanelKind::Projects))
        )
    });
    let selected = sent.iter().find_map(|m| match m {
        Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::Tree(TreeMsg::Select(key)))) => {
            Some(key.clone())
        }
        _ => None,
    });
    if sent.len() == 2 && shows_projects {
        selected
    } else {
        None
    }
}

// Called on the handler, not through `update`: `finish_update` rebuilds the
// hand-made tree from the (sheet-less) project, which is not under test.
#[test]
fn reveal_in_projects_opens_the_folders_above_the_row_and_selects_it() {
    // Joined as the tree joins it, so the separator is the platform's.
    let file = Path::new("/w/proj").join("b.snxsch");
    let mut app = app_with_project_tree(&file.to_string_lossy(), CaseFold::PRESERVE);
    let key = app
        .project_tree_key_of_file(&file)
        .expect("the project lists b");
    let tree = app.document_view.panel_ctx.project_tree.as_slice();
    let row = resolve_path(tree, &key).expect("key resolves");
    assert_eq!(
        get_node(tree, &row).map(|n| n.label.as_str()),
        Some("b.snxsch")
    );

    let task = app.handle_tab_context_action(TabContextAction::RevealInProjects(0));
    let tree = &app.document_view.panel_ctx.project_tree;
    assert!(tree[0].expanded && tree[0].children[0].expanded);
    assert_eq!(
        revealed_key(task),
        Some(key),
        "show Projects, then the tree's own Select of the row"
    );
}

#[test]
fn reveal_in_projects_does_nothing_for_a_file_no_project_lists() {
    let mut app = app_with_project_tree("/w/elsewhere/b.snxsch", CaseFold::PRESERVE);
    let task = app.handle_tab_context_action(TabContextAction::RevealInProjects(0));
    assert!(crate::persist::run_task::outputs(task).is_empty());
    assert!(!app.document_view.panel_ctx.project_tree[0].expanded);
}

/// The tab and the tree name one file under the project volume's case rule,
/// as saving does: a case-folding volume matches `B.snxsch` to `b.snxsch`,
/// a case-preserving one does not.
#[test]
fn reveal_in_projects_compares_paths_under_the_project_case_rule() {
    let mut folded = app_with_project_tree("/w/proj/B.snxsch", CaseFold::from_probe(true));
    let task = folded.handle_tab_context_action(TabContextAction::RevealInProjects(0));
    assert!(revealed_key(task).is_some(), "B matches b when folded");

    let mut preserved = app_with_project_tree("/w/proj/B.snxsch", CaseFold::PRESERVE);
    let task = preserved.handle_tab_context_action(TabContextAction::RevealInProjects(0));
    assert!(crate::persist::run_task::outputs(task).is_empty());
}

// ─── "+N" overflow menu ───────────────────────────────────────────

#[test]
fn picking_a_hidden_tab_makes_it_active_and_closes_the_menu() {
    let mut app = app_with_tabs(&["a.snxfpt", "b.snxfpt", "c.snxfpt", "d.snxfpt"], 0);
    main_tab_message(&mut app, TabMessage::OverflowMenuToggled);
    assert!(app.ui_state.tab_overflow_menu_open);
    main_tab_message(&mut app, TabMessage::OverflowTabPicked(3));
    assert_eq!(app.document_state.active_tab, 3);
    assert!(!app.ui_state.tab_overflow_menu_open);
}

#[test]
fn a_pick_past_the_last_tab_only_closes_the_menu() {
    let mut app = app_with_tabs(&["a.snxfpt", "b.snxfpt"], 1);
    main_tab_message(&mut app, TabMessage::OverflowMenuToggled);
    main_tab_message(&mut app, TabMessage::OverflowTabPicked(7));
    assert_eq!(app.document_state.active_tab, 1);
    assert!(!app.ui_state.tab_overflow_menu_open);
}

// ─── Find a tab (#2697) ───────────────────────────────────────────

#[test]
fn typing_in_find_a_tab_keeps_the_text_and_the_cross_empties_it() {
    let mut app = app_with_tabs(&["power.snxfpt", "usb.snxfpt"], 0);
    main_tab_message(&mut app, TabMessage::FindQueryChanged("usb".into()));
    assert_eq!(app.ui_state.tab_find.query, "usb");
    main_tab_message(&mut app, TabMessage::FindCleared);
    assert!(app.ui_state.tab_find.query.is_empty());
}

/// Enter makes the first match active and empties the field, so the whole
/// strip shows again; a blank field or no match changes nothing.
#[test]
fn enter_in_find_a_tab_activates_the_first_match_and_empties_the_field() {
    let mut app = app_with_tabs(&["power.snxfpt", "usb-a.snxfpt", "usb-c.snxfpt"], 0);
    main_tab_message(&mut app, TabMessage::FindQueryChanged("USB".into()));
    main_tab_message(&mut app, TabMessage::FindSubmitted);
    assert_eq!(app.document_state.active_tab, 1);
    assert!(app.ui_state.tab_find.query.is_empty());

    main_tab_message(&mut app, TabMessage::FindQueryChanged("nothing".into()));
    main_tab_message(&mut app, TabMessage::FindSubmitted);
    assert_eq!(app.document_state.active_tab, 1);
    assert_eq!(app.ui_state.tab_find.query, "nothing");

    main_tab_message(&mut app, TabMessage::FindQueryChanged("  ".into()));
    main_tab_message(&mut app, TabMessage::FindSubmitted);
    assert_eq!(app.document_state.active_tab, 1);
}

/// The field is the main window's: another window's strip cannot type in it,
/// submit it or clear it.
#[test]
fn find_a_tab_ignores_other_windows() {
    let mut app = app_with_tabs(&["power.snxfpt", "usb.snxfpt"], 0);
    let other = iced::window::Id::unique();
    let _ = app.handle_document_tab_message(other, TabMessage::FindQueryChanged("usb".into()));
    assert!(app.ui_state.tab_find.query.is_empty());
    app.ui_state.tab_find.query = "usb".into();
    let _ = app.handle_document_tab_message(other, TabMessage::FindSubmitted);
    assert_eq!(app.document_state.active_tab, 0);
    let _ = app.handle_document_tab_message(other, TabMessage::FindCleared);
    assert_eq!(app.ui_state.tab_find.query, "usb");
}
