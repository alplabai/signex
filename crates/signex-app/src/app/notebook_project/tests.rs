//! The project's Design Notebook: which notebook a request means, the
//! commands that reach it, and the Projects tree's notebook row.

use std::path::PathBuf;

use signex_widgets::tree_view::{TreeKey, TreeMsg, TreeNode};

use super::{NotebookMsg, NotebookTarget, has_notebook, is_notebook_row, notebook_file};
use crate::app::command::{CommandArgs, bridge};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, ProjectMsg, Signex};
use crate::keymap::AppCommandId;

const DIR: &str = "/w/buck-3v3";

fn notebook_in(dir: &str) -> PathBuf {
    PathBuf::from(dir).join("notebook").join("design.snxnbk")
}

/// How many lines a step said in Messages.
fn said_by(step: impl FnOnce()) -> u64 {
    let before = crate::diagnostics::said_on_this_thread();
    step();
    crate::diagnostics::said_on_this_thread() - before
}

#[test]
fn a_named_project_means_its_notebook_file() {
    let app = app_workspace(DIR, &["top.snxsch"]);
    let id = app.document_state.projects[0].id;
    assert_eq!(
        app.notebook_target(Some(id)),
        Some(NotebookTarget {
            project: id,
            path: notebook_in(DIR),
        })
    );
}

#[test]
fn no_project_named_means_the_active_project() {
    let app = app_workspace(DIR, &["top.snxsch"]);
    let id = app.document_state.projects[0].id;
    let target = app.notebook_target(None).expect("the active project");
    assert_eq!(target.project, id);
    assert_eq!(target.path, notebook_file(&app.document_state.projects[0]));
}

#[test]
fn with_no_project_open_a_request_means_nothing_and_says_so() {
    let (mut app, _boot) = Signex::new();
    assert_eq!(app.notebook_target(None), None);
    let said = said_by(|| {
        let _ = app.dispatch_notebook_message(NotebookMsg::OpenRequested { project: None });
    });
    assert_eq!(said, 1);
}

/// Until the tab, the badges, the generator and the export land, each
/// request is said in Messages, so no row or key is silent.
#[test]
fn every_request_is_said_in_messages() {
    let mut app = app_workspace(DIR, &["top.snxsch"]);
    for msg in [
        NotebookMsg::OpenRequested { project: None },
        NotebookMsg::GenerateRequested { project: None },
        NotebookMsg::ExportPdfRequested { project: None },
        NotebookMsg::BadgesToggled,
    ] {
        let said = said_by(|| {
            let _ = app.dispatch_notebook_message(msg.clone());
        });
        assert_eq!(said, 1, "{msg:?}");
    }
}

/// `update` routes the project's notebook messages to this slice.
#[test]
fn a_notebook_message_is_a_project_message_routed_here() {
    let message: Message = NotebookMsg::BadgesToggled.into();
    assert!(matches!(
        message,
        Message::Project(ProjectMsg::Notebook(NotebookMsg::BadgesToggled))
    ));
    let mut app = app_workspace(DIR, &["top.snxsch"]);
    let said = said_by(|| {
        let _ = app.update(message);
    });
    assert!(said >= 1, "the request reached no handler");
}

/// Every notebook command reaches its request, for the active document's
/// project.
#[test]
fn every_notebook_command_reaches_its_request() {
    let cases = [
        (
            "open_design_notebook",
            NotebookMsg::OpenRequested { project: None },
        ),
        (
            "generate_design_notebook",
            NotebookMsg::GenerateRequested { project: None },
        ),
        (
            "export_notebook_pdf",
            NotebookMsg::ExportPdfRequested { project: None },
        ),
        ("toggle_notebook_badges", NotebookMsg::BadgesToggled),
    ];
    for (id, want) in cases {
        let command = AppCommandId::new(id).expect("a catalog id");
        let got = bridge::core_to_message(&command, &CommandArgs::none());
        assert!(
            matches!(&got, Some(Message::Project(ProjectMsg::Notebook(msg)))
                if format!("{msg:?}") == format!("{want:?}")),
            "{id}: {got:?}"
        );
    }
}

#[test]
fn add_new_opens_the_notebook_of_the_clicked_project_only() {
    let mut app = app_workspace(DIR, &["top.snxsch"]);
    let mut open_at = |path: &[usize]| {
        said_by(|| {
            let _ = app.open_design_notebook_at(path);
        })
    };
    assert_eq!(open_at(&[0]), 1);
    // A tree path that names no project names no notebook either.
    assert_eq!(open_at(&[7]), 0);
    assert_eq!(open_at(&[]), 0);
}

#[test]
fn the_tree_lists_the_notebook_once_the_probe_found_it() {
    let mut app = app_workspace(DIR, &["top.snxsch"]);
    let project = &app.document_state.projects[0];
    assert!(!has_notebook(project, &app.document_state.project_fs.facts));
    app.refresh_panel_ctx();
    assert_eq!(notebook_row(&app), None, "not probed yet: no row");

    app.document_state
        .project_fs
        .facts
        .set_exists(notebook_in(DIR), true);
    let project = &app.document_state.projects[0];
    assert!(has_notebook(project, &app.document_state.project_fs.facts));
    app.refresh_panel_ctx();
    let key = notebook_row(&app).expect("the notebook row");
    assert_eq!(key.last().map(String::as_str), Some(NOTEBOOK_ROW_KEY));
}

#[test]
fn a_double_click_on_the_notebook_row_opens_the_notebook() {
    // A folder name no other test logs, so the shared ring can be counted.
    const OWN: &str = "/w/nb-row-double-click";
    let mut app = app_workspace(OWN, &["top.snxsch"]);
    app.document_state
        .project_fs
        .facts
        .set_exists(notebook_in(OWN), true);
    app.refresh_panel_ctx();
    let key = notebook_row(&app).expect("the notebook row");
    let select = || {
        Message::Dock(crate::dock::DockMessage::Panel(
            crate::panels::PanelMsg::Tree(TreeMsg::Select(key.clone())),
        ))
    };
    // Both clicks are handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let opened = || caught.count("Design Notebook: Open /w/nb-row-double-click");
    let _ = app.update(select());
    assert_eq!(opened(), 0, "one click opens nothing");
    let _ = app.update(select());
    assert_eq!(opened(), 1, "the double-click opens the project's notebook");
}

#[test]
fn the_notebook_row_key_is_the_notebook_path_in_the_project() {
    assert_eq!(
        NOTEBOOK_ROW_KEY,
        format!(
            "{}/{}",
            signex_notebook::NOTEBOOK_DIR,
            signex_notebook::DEFAULT_NOTEBOOK_FILE
        )
    );
}

#[test]
fn a_notebook_row_is_a_snxnbk_file() {
    assert!(is_notebook_row("design.snxnbk"));
    assert!(!is_notebook_row("design.snxsch"));
    assert!(!is_notebook_row("Source Documents"));
}

/// The palette finds the notebook by "notebook" and by "wiki", the old
/// panel's name (mockup row 60b).
#[test]
fn the_palette_finds_the_notebook_by_notebook_and_by_wiki() {
    let app = app_workspace(DIR, &["top.snxsch"]);
    let catalog = crate::app::command_palette::build_catalog(&app);
    for query in ["notebook", "wiki"] {
        let hits: Vec<&str> = crate::app::command_palette::rank_results(&catalog, query)
            .into_iter()
            .map(|(idx, _)| catalog[idx].label.as_str())
            .collect();
        assert!(
            hits.contains(&"Open the Design Notebook of the project (Wiki)"),
            "{query}: {hits:?}"
        );
    }
}

/// #3189, mockup row 60b: the Wiki dock panel is retired, so a "wiki"
/// search lists the notebook first and offers no panel to open.
#[test]
fn a_wiki_search_lists_the_notebook_first_and_no_wiki_panel() {
    let app = app_workspace(DIR, &["top.snxsch"]);
    let catalog = crate::app::command_palette::build_catalog(&app);
    let hits: Vec<&str> = crate::app::command_palette::rank_results(&catalog, "wiki")
        .into_iter()
        .map(|(idx, _)| catalog[idx].label.as_str())
        .collect();
    assert_eq!(
        hits.first().copied(),
        Some("Open the Design Notebook of the project (Wiki)"),
        "{hits:?}"
    );
    assert!(
        !hits.iter().any(|h| h.starts_with("Open Panel")),
        "a panel answers \"wiki\": {hits:?}"
    );
}

const NOTEBOOK_ROW_KEY: &str = crate::panels::NOTEBOOK_ROW_KEY;

/// The key of the tree row keyed as the notebook, if the tree has one.
fn notebook_row(app: &Signex) -> Option<TreeKey> {
    fn walk(nodes: &[TreeNode], prefix: &mut TreeKey) -> Option<TreeKey> {
        for node in nodes {
            prefix.push(node.key.clone());
            if node.key == NOTEBOOK_ROW_KEY {
                return Some(prefix.clone());
            }
            if let Some(found) = walk(&node.children, prefix) {
                return Some(found);
            }
            prefix.pop();
        }
        None
    }
    walk(&app.document_view.panel_ctx.project_tree, &mut Vec::new())
}

/// #3080: a confined write refuses a target that climbs with `..` past
/// folders not made yet (made for it, they would lead out), and one whose
/// deepest existing part is a link that leads nowhere; a plain new file in
/// the project is still written.
#[cfg(unix)]
#[test]
fn a_confined_write_refuses_a_climb_and_a_dangling_link() {
    use super::confined_write;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let confine = Some(dir.path());
    let notebook = dir.path().join("notebook");
    std::fs::create_dir_all(&notebook).unwrap();
    let outside_name = outside.path().file_name().unwrap();
    let climb = notebook
        .join("new/../../..")
        .join(outside_name)
        .join("x.csv");
    assert!(confined_write(confine, &climb).is_err(), "a climb");
    std::os::unix::fs::symlink(outside.path().join("gone"), notebook.join("attachments")).unwrap();
    let dangling = notebook.join("attachments/scope/x.csv");
    assert!(
        confined_write(confine, &dangling).is_err(),
        "a dangling link"
    );
    let inside = notebook.join("chapters/new.snxnbk");
    assert!(
        confined_write(confine, &inside).is_ok(),
        "a new file inside"
    );
    assert!(confined_write(None, &climb).is_ok(), "a person's write");
}

/// #3080 review: a `..` through folders that exist is resolved with them,
/// so `out/../x.pdf` and a project folder named through `..` are still
/// written; a `..` through a link out of the project is still refused.
#[cfg(unix)]
#[test]
fn a_confined_write_resolves_a_climb_through_folders_that_exist() {
    use super::confined_write;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("out")).unwrap();
    let confine = Some(dir.path());
    let back = dir.path().join("out/../x.pdf");
    assert!(confined_write(confine, &back).is_ok(), "out/../x.pdf");
    let named = dir.path().join("out/..");
    assert!(
        confined_write(Some(named.as_path()), &named.join("notebook/x.csv")).is_ok(),
        "a project folder named through .."
    );
    std::fs::create_dir_all(outside.path().join("sub")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("sub"), dir.path().join("link")).unwrap();
    let through = dir.path().join("link/../x.pdf");
    assert!(
        confined_write(confine, &through).is_err(),
        "a climb through a link out"
    );
}

/// #3080 review: a held chapter is taken by a confined run only while its
/// place resolves inside the project: a link out, a link that leads
/// nowhere and a file that is gone are all refused. The notebook file may
/// not be on disk yet (a new notebook), and is taken then.
#[cfg(unix)]
#[test]
fn a_held_file_is_taken_only_while_it_resolves_inside() {
    use super::held_inside;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let folder = dir.path().join("notebook");
    std::fs::create_dir_all(folder.join("chapters")).unwrap();
    std::fs::write(folder.join("chapters/in.snxnbk"), "= In\n").unwrap();
    std::fs::write(outside.path().join("k.snxnbk"), "= Out\n").unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("k.snxnbk"),
        folder.join("chapters/out.snxnbk"),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("gone"),
        folder.join("chapters/dangling.snxnbk"),
    )
    .unwrap();
    let main = "design.snxnbk";
    let held = |path: &str| held_inside(dir.path(), &folder, main, path);
    assert!(held("chapters/in.snxnbk").is_ok());
    assert!(held(main).is_ok(), "a notebook not saved yet");
    for path in [
        "chapters/out.snxnbk",
        "chapters/dangling.snxnbk",
        "chapters/gone.snxnbk",
    ] {
        assert!(held(path).is_err(), "{path}");
    }
}

/// The extension check takes each extension a format has, in any case, and
/// its refusal names them all; one extension reads as `export_path` says it.
#[test]
fn the_extension_check_takes_every_extension_and_names_them() {
    use signex_i18n::RenderTranslatable as _;
    use std::path::Path;

    use super::{export_path, target_extension};
    let step = ["step", "stp"];
    for name in ["m.step", "m.stp", "M.STP", "dir.x/m.Step"] {
        assert!(target_extension(Path::new(name), &step).is_ok(), "{name}");
    }
    for name in ["m.txt", "m", "m.step.txt", ".step"] {
        let wrong = target_extension(Path::new(name), &step).unwrap_err();
        let wrong = wrong.render_en_us();
        assert!(wrong.contains(".step/.stp"), "{name}: {wrong}");
    }
    let single = target_extension(Path::new("m.txt"), &["pdf"]).unwrap_err();
    let path = export_path(Path::new(DIR), Path::new("m.txt"), "pdf").unwrap_err();
    assert!(single.render_en_us().contains("a .pdf file"));
    assert_eq!(
        path.render_en_us(),
        target_extension(&Path::new(DIR).join("m.txt"), &["pdf"])
            .unwrap_err()
            .render_en_us()
    );
}
