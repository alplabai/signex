//! A row of the project tree opens by the file types File > Open takes, by a
//! double click and by Open in its menu alike.

use std::path::{Path, PathBuf};

use signex_types::project::{LibraryEntry, LibraryEntryKind};
use signex_widgets::tree_view::{TreeKey, TreeMsg, TreeNode, key_of};

use super::*;
use crate::app::ProjectTreeAction;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::handlers::menu::export::write::settle as run_to_end;
use crate::app::runtime::sheet_tree_tests::{settle, write_sheet};
use crate::panels::{PanelKind, PanelMsg};

/// How the person opens a row.
#[derive(Debug, Clone, Copy)]
enum Way {
    DoubleClick,
    MenuOpen,
}

const WAYS: [Way; 2] = [Way::DoubleClick, Way::MenuOpen];

fn write_board(path: &Path) {
    let text = signex_types::format::SnxPcb::new(empty_board())
        .write_string()
        .expect("encode");
    std::fs::write(path, text).expect("write board");
}

fn write_symbol(path: &Path) {
    use signex_library::{Symbol, SymbolFile};
    let text = SymbolFile::from_symbol(Symbol::empty("s"))
        .to_toml_string()
        .expect("encode");
    std::fs::write(path, text).expect("write symbol");
}

fn library(path: PathBuf) -> LibraryEntry {
    LibraryEntry {
        path,
        kind: LibraryEntryKind::Shared,
        library_id: None,
        unknown: Default::default(),
    }
}

/// A project in `dir` with these files, its folder bound and its tree built.
fn project_app(dir: &Path, sheets: &[&str], board: Option<&str>, libraries: &[&Path]) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let mut app = app_workspace(&dir.to_string_lossy(), sheets);
    app.configure_ports(crate::configure::native::native_ports())
        .expect("the native set has every required port");
    let data = &mut app.document_state.projects[0].data;
    data.pcb_file = board.map(str::to_string);
    data.libraries = (libraries.iter())
        .map(|path| library(path.to_path_buf()))
        .collect();
    let project = app.document_state.projects[0].id;
    let bind = app.bind_project_root(project, dir);
    run_to_end(&mut app, bind);
    settle(&mut app, false);
    app
}

/// The tree path of the first row whose label starts with `name`.
fn find_row(nodes: &[TreeNode], name: &str) -> Option<Vec<usize>> {
    nodes.iter().enumerate().find_map(|(index, node)| {
        if node.label.starts_with(name) {
            return Some(vec![index]);
        }
        find_row(&node.children, name).map(|below| std::iter::once(index).chain(below).collect())
    })
}

fn row(app: &Signex, name: &str) -> (TreeKey, String) {
    let tree = app.document_view.panel_ctx.project_tree.as_slice();
    let path = find_row(tree, name).unwrap_or_else(|| panic!("no row {name}"));
    let node = signex_widgets::tree_view::get_node(tree, &path).expect("the row");
    let label = node.label.clone();
    (key_of(tree, &path).expect("its key"), label)
}

fn open_row(app: &mut Signex, name: &str, way: Way) {
    let (key, _) = row(app, name);
    let task = match way {
        Way::DoubleClick => {
            let select = PanelMsg::Tree(TreeMsg::Select(key));
            let _first = app.handle_dock_project_navigation_panel_message(&select);
            (app.handle_dock_project_navigation_panel_message(&select)).expect("a tree message")
        }
        Way::MenuOpen => app.handle_project_tree_action(ProjectTreeAction::OpenNode(key)),
    };
    run_to_end(app, task);
}

fn open_tabs(app: &Signex) -> Vec<String> {
    (app.document_state.tabs.iter())
        .filter_map(|tab| tab.path.file_name()?.to_str().map(str::to_string))
        .collect()
}

fn logged(app: &Signex, needle: &str) -> bool {
    (app.document_view.panel_ctx.diagnostics.iter()).any(|entry| entry.message.contains(needle))
}

#[test]
fn a_row_opens_its_document_whatever_the_letter_case_of_its_extension() {
    for way in WAYS {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        write_sheet(dir, "Main.SNXSCH", &[]);
        write_board(&dir.join("Main.SNXPCB"));
        write_symbol(&dir.join("Part.SNXSYM"));
        let part = dir.join("Part.SNXSYM");
        let mut app = project_app(dir, &["Main.SNXSCH"], Some("Main.SNXPCB"), &[&part]);

        for name in ["Main.SNXSCH", "Main.SNXPCB", "Part.SNXSYM"] {
            open_row(&mut app, name, way);
            assert!(open_tabs(&app).contains(&name.to_string()), "{way:?}");
        }
    }
}

/// A Save As writes the sheet or board, which no tab shows: its row opens no
/// tab with the old content (#4564), and opens the file once the write ended.
#[test]
fn a_row_of_a_file_being_written_opens_nothing_until_the_write_ended() {
    for name in ["Main.snxsch", "Main.snxpcb"] {
        for way in WAYS {
            let tmp = tempfile::tempdir().expect("tempdir");
            write_sheet(tmp.path(), "Main.snxsch", &[]);
            write_board(&tmp.path().join("Main.snxpcb"));
            let mut app = project_app(tmp.path(), &["Main.snxsch"], Some("Main.snxpcb"), &[]);
            let file = tmp.path().join(name);
            let writing = (app.document_state.document_saves).begin(file.clone(), Vec::new());
            let caught = crate::test_scope::OwnLines::begin();

            open_row(&mut app, name, way);
            assert!(open_tabs(&app).is_empty(), "{name} {way:?}");
            assert!(caught.said("is still running, so it was not opened"));

            drop(writing);
            app.document_state.document_saves.finish(&file);
            // By the menu: a third click is not a new double click.
            open_row(&mut app, name, Way::MenuOpen);
            assert_eq!(open_tabs(&app), [name], "{way:?}");
        }
    }
}

/// Show History opens the file first, so it waits for the save as well: the
/// panel stays closed and nothing is left that a later open would show it by.
#[test]
fn show_history_of_a_file_being_written_leaves_the_panel_until_the_write_ended() {
    for name in ["Main.snxsch", "Main.snxpcb"] {
        let tmp = tempfile::tempdir().expect("tempdir");
        write_sheet(tmp.path(), "Main.snxsch", &[]);
        write_board(&tmp.path().join("Main.snxpcb"));
        let mut app = project_app(tmp.path(), &["Main.snxsch"], Some("Main.snxpcb"), &[]);
        let _ = app.document_view.dock.close_panel(PanelKind::History);
        assert!(!app.is_panel_open(PanelKind::History));
        let file = tmp.path().join(name);
        let _writing = (app.document_state.document_saves).begin(file.clone(), Vec::new());
        let caught = crate::test_scope::OwnLines::begin();

        let (key, _) = row(&app, name);
        let task = app.handle_project_tree_action(ProjectTreeAction::ShowHistory(key));
        run_to_end(&mut app, task);

        assert!(caught.said("is still running, so it was not opened"));
        assert!(open_tabs(&app).is_empty(), "{name}");
        assert!(!app.is_panel_open(PanelKind::History), "{name}");
        assert!(!app.document_view.history.ui.filter.this_file_only);
        assert!(app.ui_state.pending_tree_history.is_none(), "{name}");

        app.document_state.document_saves.finish(&file);
        let (key, _) = row(&app, name);
        let task = app.handle_project_tree_action(ProjectTreeAction::ShowHistory(key));
        run_to_end(&mut app, task);
        assert_eq!(open_tabs(&app), [name]);
        assert!(app.is_panel_open(PanelKind::History), "{name}");
    }
}

#[test]
fn a_listed_board_with_a_development_time_name_is_refused_from_its_row() {
    for extension in ["standard_pcb", "STANDARD_PCB"] {
        for way in WAYS {
            let name = format!("RowRefused.{extension}");
            let tmp = tempfile::tempdir().expect("tempdir");
            write_board(&tmp.path().join(&name));
            let mut app = project_app(tmp.path(), &[], Some(&name), &[]);
            let caught = crate::test_scope::OwnLines::begin();

            open_row(&mut app, &name, way);

            let reason = format!(
                "{name} is not read: its extension is .{extension}, and a board file has the \
                 extension .snxpcb"
            );
            assert!(open_tabs(&app).is_empty(), "{name} {way:?}");
            assert!(caught.said(&reason), "{way:?}: {:?}", caught.messages());
        }
    }
}

/// The project lists the file, so its row is selected and says why it does
/// not open, whatever the extension is, in the words of a sheet's readers.
#[test]
fn a_listed_sheet_without_a_sheets_name_is_refused_from_its_row() {
    for extension in ["standard_sch", "txt"] {
        for way in WAYS {
            let name = format!("SheetRefused.{extension}");
            let tmp = tempfile::tempdir().expect("tempdir");
            write_sheet(tmp.path(), &name, &[]);
            let mut app = project_app(tmp.path(), &[&name], None, &[]);
            let (key, _) = row(&app, &name);
            let caught = crate::test_scope::OwnLines::begin();

            open_row(&mut app, &name, way);

            let reason = format!(
                "{name} is not read: its extension is .{extension}, and a sheet file has the \
                 extension .snxsch"
            );
            let selected = app.document_view.panel_ctx.project_tree_selected.clone();
            assert_eq!(selected, Some(key), "{name} {way:?}");
            assert!(open_tabs(&app).is_empty(), "{name} {way:?}");
            assert!(caught.said(&reason), "{way:?}: {:?}", caught.messages());
        }
    }
}

/// A row of a file the project lists neither as a sheet nor as its board
/// keeps the general refusal.
#[test]
fn a_row_the_project_does_not_list_keeps_the_general_refusal() {
    let tmp = tempfile::tempdir().expect("tempdir");
    write_board(&tmp.path().join("main.snxpcb"));
    let mut app = project_app(tmp.path(), &[], Some("main.snxpcb"), &[]);
    let name = "other.standard_pcb";
    let file = TreeNode::leaf(name, signex_widgets::tree_view::TreeIcon::File);
    let documents = &mut app.document_view.panel_ctx.project_tree[0].children[0];
    documents.children.push(file);
    let path = [0, 0, documents.children.len() - 1];

    let refused = app.open_project_tree_document(&path, name.to_string());

    let why = refused.err().map(|error| error.to_string());
    let want = format!("unsupported project tree document: {name}");
    assert_eq!(why, Some(want));
}

/// A file the project does not list as a document does nothing.
#[test]
fn a_row_of_an_ordinary_file_is_neither_selected_nor_refused() {
    for way in WAYS {
        let tmp = tempfile::tempdir().expect("tempdir");
        write_sheet(tmp.path(), "top.snxsch", &[]);
        write_board(&tmp.path().join("main.snxpcb"));
        let mut app = project_app(tmp.path(), &["top.snxsch"], Some("main.snxpcb"), &[]);
        let name = "ordinary-row.json";
        let file = TreeNode::leaf(name, signex_widgets::tree_view::TreeIcon::File);
        let documents = &mut app.document_view.panel_ctx.project_tree[0].children[0];
        documents.children.push(file);
        // A refusal would be logged in `update`, on this thread.
        let caught = crate::test_scope::OwnLines::begin();

        open_row(&mut app, name, way);

        let panel = &app.document_view.panel_ctx;
        assert_eq!(panel.project_tree_selected, None, "{way:?}");
        assert!(open_tabs(&app).is_empty(), "{way:?}");
        assert_eq!(caught.count(name), 0, "{way:?}");
    }
}

/// The row stays, opens nothing and gives the reason it always gave.
#[test]
fn a_missing_file_is_refused_with_the_same_reason_in_any_letter_case() {
    for name in ["gone.snxpcb", "gone.SNXPCB"] {
        for way in WAYS {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut app = project_app(tmp.path(), &[], Some(name), &[]);
            assert_eq!(row(&app, name).1, format!("{name}  (missing)"));

            open_row(&mut app, name, way);

            let path = tmp.path().join(name);
            let reason = format!("project tree file does not exist: {}", path.display());
            assert!(open_tabs(&app).is_empty(), "{name} {way:?}");
            assert!(logged(&app, &reason), "{name} {way:?}");
        }
    }
}

/// A library row stands for the file its project lists, not for a file of
/// that name in the project's folder.
#[test]
fn a_library_row_names_the_listed_library_in_any_letter_case() {
    for name in ["Power.snxlib", "Power.SNXLIB"] {
        let tmp = tempfile::tempdir().expect("tempdir");
        let shared = tempfile::tempdir().expect("tempdir");
        let listed = shared.path().join(name);
        let mut app = project_app(tmp.path(), &[], None, &[&listed]);
        let tree = app.document_view.panel_ctx.project_tree.as_slice();
        let path = find_row(tree, name).expect("the library row");
        let (_, label) = row(&app, name);

        assert_eq!(app.tree_path_to_file_path(&path), Some(listed), "{name}");
        let opened = app.open_project_tree_document(&path, label);
        assert!(opened.is_ok(), "{name}: {opened:?}");
    }
}
