//! #3179 (mockup row 171): the sync check of an open diagram, and #3178:
//! File ▸ New ▸ Block Diagram and Add New ▸ Block Diagram fill a new
//! diagram from the hierarchy. Driven through `Signex::update` with the
//! tasks settled; the tab read with the layout probe in Graphite Light and
//! Dark.

use std::path::{Path, PathBuf};

use iced::Size;
use signex_types::block_diagram::DiagramChange;
use signex_types::theme::{ThemeId, theme_tokens};

use super::tests::{app_on, write_hierarchy};
use super::{BlockDiagramSyncMsg, SyncChecked};
use crate::app::block_diagram::{
    BlockDiagramMsg, ReviewEvent, SyncFound, SyncState, SyncStatus, TabEvent,
};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, ProjectMsg, ProjectTreeAction, Signex};
use crate::keymap::AppCommandId;
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::task_driver::TaskDriver;

const WINDOW: Size = Size::new(1600.0, 900.0);
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    TaskDriver::new().settle(app, task).expect("settles");
}

fn send(app: &mut Signex, path: &Path, event: TabEvent) {
    let task = app.update(Message::from(BlockDiagramMsg::Tab {
        path: path.to_path_buf(),
        event,
    }));
    settle(app, task);
}

fn texts(app: &Signex, path: &Path) -> Vec<String> {
    lay_out_texts(app.view_block_diagram_tab(path.to_path_buf()), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn state(app: &Signex, path: &Path) -> SyncState {
    app.open_diagram_view(path).expect("open").sync.state()
}

/// Alpha and Beta generated to `ProjectA.snxblk` and opened in its tab.
fn opened(dir: &Path) -> (Signex, PathBuf) {
    write_hierarchy(dir, &[("Alpha", "a.snxsch"), ("Beta", "b.snxsch")]);
    let mut app = app_on(dir);
    let project = format!("document={}", dir.join("ProjectA.snxprj").display());
    let command = AppCommandId::new("generate_block_diagram").expect("catalog id");
    let args = CommandArgs::parse_operands(&command, &[&project]).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    settle(&mut app, task);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let file = dir.join("ProjectA.snxblk");
    let task = app.open_block_diagram_file(file.clone());
    settle(&mut app, task);
    (app, file)
}

#[test]
fn an_opened_diagram_in_step_with_its_sheets_reads_in_sync() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = opened(dir.path());
    assert_eq!(
        state(&app, &file),
        SyncState::InSync {
            sheets: 2,
            connections: 0
        }
    );
    let tab = app.open_diagram_view(&file).expect("open");
    let derived = tab.sync.derived.as_ref().expect("the hierarchy as read");
    let names: Vec<&str> = derived.blocks.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "Beta"]);
    for id in THEMES {
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let shown = texts(&app, &file);
        assert!(
            shown
                .iter()
                .any(|t| t == "In sync · 2 sheets · 0 connections"),
            "{id:?}: {shown:?}"
        );
        assert!(
            !shown
                .iter()
                .any(|t| t == "The hierarchy changed since this diagram was built."),
            "{id:?}: no banner while in sync"
        );
    }
}

#[test]
fn a_changed_hierarchy_shows_the_pill_and_the_banner_and_changes_nothing() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = opened(dir.path());
    let bytes = std::fs::read(&file).expect("bytes");
    let before = app.document_state.block_diagrams.editors[&file].clone();
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch"), ("Gamma", "c.snxsch")]);
    let task = app.check_block_diagram_sync(&file);
    settle(&mut app, task);

    // Gamma is new and Beta's sheet left: two changes, unlinking counted.
    assert_eq!(state(&app, &file), SyncState::OutOfSync { changes: 2 });
    let changes = &app.open_diagram_view(&file).expect("open").sync.changes;
    assert!(
        changes
            .iter()
            .any(|c| matches!(c, DiagramChange::BlockAdded { name, .. } if name == "Gamma"))
    );
    assert!(
        changes
            .iter()
            .any(|c| matches!(c, DiagramChange::SheetRemoved { .. }))
    );
    // The check never touches the diagram, its history or its file.
    let after = &app.document_state.block_diagrams.editors[&file];
    assert_eq!(after.diagram, before.diagram);
    assert_eq!(after.undo.len(), before.undo.len());
    assert!(!after.is_dirty());
    assert_eq!(
        std::fs::read(&file).expect("bytes"),
        bytes,
        "nothing written"
    );

    for id in THEMES {
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let shown = texts(&app, &file);
        for line in [
            "2 changes in the hierarchy",
            "The hierarchy changed since this diagram was built.",
            "Re-sync applies the changes and keeps your layout.",
            "Show changes",
        ] {
            assert!(shown.iter().any(|t| t == line), "{id:?}: {line}: {shown:?}");
        }
        assert!(
            !shown.iter().any(|t| t.contains("is new in the hierarchy")),
            "{id:?}: the list waits for Show changes"
        );
    }

    // Show changes expands the banner into the change list; Hide closes it.
    let pressed: Vec<TabEvent> = messages_on_click(
        app.view_block_diagram_tab(file.clone()),
        WINDOW,
        "Show changes",
    )
    .into_iter()
    .filter_map(|m| match m {
        Message::BlockDiagram(BlockDiagramMsg::Tab { event, .. }) => Some(event),
        _ => None,
    })
    .collect();
    assert_eq!(pressed, [TabEvent::ShowChangesToggled(true)]);
    send(&mut app, &file, TabEvent::ShowChangesToggled(true));
    for id in THEMES {
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let shown = texts(&app, &file);
        assert!(
            shown
                .iter()
                .any(|t| t == "Gamma (c.snxsch) is new in the hierarchy"),
            "{id:?}: {shown:?}"
        );
        assert!(shown.iter().any(|t| t == "Hide changes"), "{id:?}");
    }
    assert_eq!(
        app.document_state.block_diagrams.editors[&file].diagram,
        before.diagram
    );
}

#[test]
fn a_resync_is_checked_again_when_it_lands() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = opened(dir.path());
    write_hierarchy(
        dir.path(),
        &[
            ("Alpha", "a.snxsch"),
            ("Beta", "b.snxsch"),
            ("Gamma", "c.snxsch"),
        ],
    );
    let task = app.check_block_diagram_sync(&file);
    settle(&mut app, task);
    assert_eq!(state(&app, &file), SyncState::OutOfSync { changes: 1 });
    send(&mut app, &file, TabEvent::ResyncPressed);
    assert_eq!(
        state(&app, &file),
        SyncState::InSync {
            sheets: 3,
            connections: 0
        }
    );
}

#[test]
fn focusing_the_tab_checks_it() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = opened(dir.path());
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    let index = app.block_diagram_tab(&file).expect("its tab");
    // Another diagram comes to the front; the sheets change behind it.
    app.new_block_diagram_in(app.document_state.projects[0].id, Some("Other"))
        .expect("made");
    write_hierarchy(
        dir.path(),
        &[
            ("Alpha", "a.snxsch"),
            ("Beta", "b.snxsch"),
            ("Gamma", "c.snxsch"),
        ],
    );
    let task = app.update(Message::Tab {
        window_id: main,
        msg: crate::tab_bar::TabMessage::Select(index),
    });
    settle(&mut app, task);
    assert_eq!(state(&app, &file), SyncState::OutOfSync { changes: 1 });
}

#[test]
fn picking_the_tab_from_the_overflow_menu_checks_it() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = opened(dir.path());
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    let index = app.block_diagram_tab(&file).expect("its tab");
    app.new_block_diagram_in(app.document_state.projects[0].id, Some("Other"))
        .expect("made");
    write_hierarchy(
        dir.path(),
        &[
            ("Alpha", "a.snxsch"),
            ("Beta", "b.snxsch"),
            ("Gamma", "c.snxsch"),
        ],
    );
    let task = app.update(Message::Tab {
        window_id: main,
        msg: crate::tab_bar::TabMessage::OverflowTabPicked(index),
    });
    settle(&mut app, task);
    assert_eq!(state(&app, &file), SyncState::OutOfSync { changes: 1 });
}

#[test]
fn a_probe_that_saw_a_change_checks_the_open_diagram() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = opened(dir.path());
    assert!(matches!(state(&app, &file), SyncState::InSync { .. }));
    // A sheet saved or changed on disk: the next folder probe sees it.
    write_hierarchy(
        dir.path(),
        &[
            ("Alpha", "a.snxsch"),
            ("Beta", "b.snxsch"),
            ("Gamma", "c.snxsch"),
        ],
    );
    let (generation, request) = (app.document_state.project_fs)
        .begin_probe(true)
        .expect("a probe starts");
    let mut facts = crate::app::state::project_fs::probe(&request);
    // A fact the last probe did not hold, so the facts read as changed
    // whatever the clock's resolution.
    facts.set_exists(dir.path().join("c.snxsch"), true);
    let task = app.update(Message::Project(ProjectMsg::FsFactsProbed(
        generation,
        Ok(Box::new(facts)),
    )));
    settle(&mut app, task);
    assert_eq!(state(&app, &file), SyncState::OutOfSync { changes: 1 });
}

#[test]
fn applying_the_review_leaves_the_diagram_in_sync() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = opened(dir.path());
    // Beta's sheet leaves the project: the Re-sync opens the review.
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    send(&mut app, &file, TabEvent::ResyncPressed);
    let tab = app.open_diagram_view(&file).expect("open");
    assert!(tab.review.is_some(), "the review opened");
    assert_eq!(state(&app, &file), SyncState::OutOfSync { changes: 1 });
    send(&mut app, &file, TabEvent::Review(ReviewEvent::ApplyPressed));
    assert_eq!(
        state(&app, &file),
        SyncState::InSync {
            sheets: 1,
            connections: 0
        }
    );
}

#[test]
fn a_check_from_before_a_reopen_is_dropped() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = opened(dir.path());
    let old = app.open_diagram_view(&file).expect("open").sync.generation;
    // The tab's view goes with its tab; the reopened tab starts afresh.
    app.document_view.block_diagrams.remove(&file);
    let _running = app.check_block_diagram_sync(&file);
    let fresh = app.open_diagram_view(&file).expect("open").sync.clone();
    assert!(fresh.generation > old, "the counter outlives the tab");
    let stale = SyncChecked {
        path: file.clone(),
        generation: old,
        result: Err(signex_i18n::Translatable::new(
            signex_i18n::ids::PROJECT_BLOCK_DIAGRAM_NO_PROJECT,
        )),
    };
    let task = app.update(Message::Project(ProjectMsg::BlockDiagramSync(
        BlockDiagramSyncMsg::Checked(Box::new(stale)),
    )));
    settle(&mut app, task);
    assert_eq!(app.open_diagram_view(&file).expect("open").sync, fresh);
}

#[test]
fn the_empty_state_line_waits_for_the_fill() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch"), ("Beta", "b.snxsch")]);
    let mut app = app_on(dir.path());
    let path = app
        .new_block_diagram_in(app.document_state.projects[0].id, None)
        .expect("made");
    let empty = "No blocks yet. Re-sync builds them from the sheet hierarchy.";
    // The fill's Re-sync started and has not landed.
    let running = app.update(Message::from(BlockDiagramMsg::Tab {
        path: path.clone(),
        event: TabEvent::ResyncPressed,
    }));
    assert!(app.open_diagram_view(&path).expect("open").sync.resyncing);
    for id in THEMES {
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let shown = texts(&app, &path);
        assert!(!shown.iter().any(|t| t == empty), "{id:?}: {shown:?}");
    }
    settle(&mut app, running);
    let tab = app.open_diagram_view(&path).expect("open");
    assert!(!tab.sync.resyncing, "cleared when it lands");
    assert_eq!(
        app.document_state.block_diagrams.editors[&path]
            .diagram
            .blocks
            .len(),
        2
    );
}

#[test]
fn an_overtaken_check_is_dropped() {
    let mut sync = SyncStatus::default();
    let first = sync.begin(1);
    let second = sync.begin(2);
    let found = |changes| SyncFound {
        derived: Default::default(),
        changes,
    };
    assert!(!sync.land(first, Ok(found(Vec::new()))), "the older answer");
    assert!(sync.checking, "the newer check still runs");
    assert_eq!(sync.state(), SyncState::Unknown);
    assert!(sync.land(second, Ok(found(Vec::new()))));
    assert_eq!(
        sync.state(),
        SyncState::InSync {
            sheets: 0,
            connections: 0
        }
    );

    // In the app: a landing of an older generation leaves the status be.
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = opened(dir.path());
    let now = app.open_diagram_view(&file).expect("open").sync.clone();
    let stale = SyncChecked {
        path: file.clone(),
        generation: now.generation - 1,
        result: Err(signex_i18n::Translatable::new(
            signex_i18n::ids::PROJECT_BLOCK_DIAGRAM_NO_PROJECT,
        )),
    };
    let task = app.update(Message::Project(ProjectMsg::BlockDiagramSync(
        BlockDiagramSyncMsg::Checked(Box::new(stale)),
    )));
    settle(&mut app, task);
    assert_eq!(app.open_diagram_view(&file).expect("open").sync, now);
}

#[test]
fn new_fills_the_diagram_from_the_hierarchy_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch"), ("Beta", "b.snxsch")]);
    let mut app = app_on(dir.path());
    let task = app.update(Message::from(BlockDiagramMsg::NewRequested));
    settle(&mut app, task);
    let first = dir.path().join("ProjectA.snxblk");
    let editor = &app.document_state.block_diagrams.editors[&first];
    let names: Vec<&str> = editor
        .diagram
        .blocks
        .iter()
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(names, ["Alpha", "Beta"]);
    assert_eq!(editor.undo.len(), 1, "the fill is one undo step");
    assert!(!first.exists(), "nothing is written before a save");
    assert!(matches!(
        state(&app, &first),
        SyncState::InSync { sheets: 2, .. }
    ));
    for id in THEMES {
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let shown = texts(&app, &first);
        assert!(
            !shown
                .iter()
                .any(|t| t == "No blocks yet. Re-sync builds them from the sheet hierarchy."),
            "{id:?}: a filled diagram has no empty-state line"
        );
    }

    // A second New takes the next free name and keeps the first.
    let task = app.update(Message::from(BlockDiagramMsg::NewRequested));
    settle(&mut app, task);
    let second = dir.path().join("ProjectA-2.snxblk");
    assert_eq!(app.document_state.block_diagrams.editors.len(), 2);
    assert_eq!(
        app.document_state.block_diagrams.editors[&second]
            .diagram
            .blocks
            .len(),
        2
    );
    assert_eq!(
        app.document_state.block_diagrams.editors[&first]
            .diagram
            .blocks
            .len(),
        2
    );
}

#[test]
fn a_name_found_in_the_folder_is_not_taken() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let mut app = app_on(dir.path());
    let taken = dir.path().join("ProjectA.snxblk");
    app.document_state
        .project_fs
        .facts
        .set_diagrams_in_test(dir.path().to_path_buf(), vec![taken.clone()]);
    let task = app.update(Message::from(BlockDiagramMsg::NewRequested));
    settle(&mut app, task);
    assert!(
        !app.document_state
            .block_diagrams
            .editors
            .contains_key(&taken)
    );
    assert!(
        app.document_state
            .block_diagrams
            .editors
            .contains_key(&dir.path().join("ProjectA-2.snxblk"))
    );
}

#[test]
fn add_new_in_the_projects_tree_fills_a_diagram_for_that_project() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch"), ("Beta", "b.snxsch")]);
    let mut app = app_on(dir.path());
    let key = vec![app.document_state.projects[0].id.to_string()];
    let task = app.handle_project_tree_action(ProjectTreeAction::AddNewBlockDiagram(key));
    settle(&mut app, task);
    let path = dir.path().join("ProjectA.snxblk");
    let editor = &app.document_state.block_diagrams.editors[&path];
    assert_eq!(editor.diagram.blocks.len(), 2);
    assert!(app.block_diagram_tab(&path).is_some());
    assert!(!path.exists());
}

#[test]
fn the_command_with_operands_keeps_making_an_empty_diagram() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let mut app = app_on(dir.path());
    let command = AppCommandId::new("new_block_diagram").expect("catalog id");
    let args = CommandArgs::parse_operands(&command, &["name=Plain"]).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    settle(&mut app, task);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let path = dir.path().join("Plain.snxblk");
    let editor = &app.document_state.block_diagrams.editors[&path];
    assert!(editor.diagram.blocks.is_empty());
    assert!(editor.undo.is_empty());
    // Its tab offers the empty-state line with Re-sync, in both themes.
    for id in THEMES {
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let shown = texts(&app, &path);
        assert!(
            shown
                .iter()
                .any(|t| t == "No blocks yet. Re-sync builds them from the sheet hierarchy."),
            "{id:?}: {shown:?}"
        );
    }
}
