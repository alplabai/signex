//! #2470: `annotate_schematic_quietly document=..` and
//! `force_annotate_all_schematics document=..` run the menu's numbering run
//! on the named sheet's project and answer with every change.

use std::path::Path;

use signex_engine::AnnotateMode::{Incremental, ResetAndRenumber};
use signex_types::designator::NumberingScheme::{Continuous, PageHundreds};

use super::annotate_tests::{child_path, project, root_refs, sheet_of, unit};
use crate::annotate_undo::AnnotateUndo;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::open_with;
use crate::app::path_ops::settle_task;
use crate::app::{AnnotateMsg, Message, Signex, TabInfo, TabKind};
use crate::keymap::AppCommandId;

pub(super) fn show_root_tab(app: &mut Signex, dir: &Path) {
    app.document_state.tabs.push(TabInfo {
        title: "a_root.snxsch".into(),
        path: dir.join("a_root.snxsch"),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
}

/// Run `id` headless on the sheet `sheet`, its task chain to the end.
pub(super) fn run_named(app: &mut Signex, id: &str, sheet: &Path) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a command id");
    let document = format!("document={}", sheet.display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str()]).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    settle_task(app, task);
    outcome
}

/// The designators of the sheet an engine holds at `path` (a parked one).
pub(super) fn held_refs(app: &Signex, path: &Path) -> Vec<String> {
    app.document_state
        .engines
        .get(path)
        .map(|engine| {
            (engine.document().symbols.iter())
                .map(|symbol| symbol.reference.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Each change of the answer as (sheet file name, old, new).
pub(super) fn changes(outcome: &CommandOutcome) -> Vec<(String, String, String)> {
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("the run answers with its changes: {outcome:?}");
    };
    let text = |value: &serde_json::Value| value.as_str().expect("text").to_string();
    answer["changes"]
        .as_array()
        .expect("a change list")
        .iter()
        .map(|change| {
            let sheet = text(&change["sheet"]);
            let name = Path::new(&sheet)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (name, text(&change["old"]), text(&change["new"]))
        })
        .collect()
}

pub(super) fn triple(sheet: &str, old: &str, new: &str) -> (String, String, String) {
    (sheet.to_string(), old.to_string(), new.to_string())
}

#[test]
fn the_quiet_annotate_answers_each_change_as_one_undo_group() {
    let (mut app, dir) = project(vec![unit("R?", 1, 0.0)], vec![unit("C?", 1, 0.0)]);
    app.document_state.settings.annotate_undo = AnnotateUndo::Project;
    show_root_tab(&mut app, &dir);
    let child = child_path(&dir);
    let on_disk = std::fs::read(&child).expect("child");

    let outcome = run_named(
        &mut app,
        "annotate_schematic_quietly",
        &dir.join("a_root.snxsch"),
    );

    let listed = changes(&outcome);
    let refs = (root_refs(&app, &dir), held_refs(&app, &child));
    let unchanged = std::fs::read(&child).expect("child") == on_disk;
    let parked: Vec<Vec<std::path::PathBuf>> = (app.document_state.undo_groups.values())
        .map(|group| group.parked.clone())
        .collect();
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        listed,
        [
            triple("a_root.snxsch", "R?", "R1"),
            triple("z_child.snxsch", "C?", "C1"),
        ]
    );
    assert_eq!(refs, (vec!["R1".to_string()], vec!["C1".to_string()]));
    assert!(unchanged, "`edit` never writes a file");
    assert_eq!(parked, [vec![child]], "one undo step for the whole run");
}

/// The menu's run and the named run number the same project alike.
#[test]
fn the_menu_run_and_the_named_run_number_alike() {
    for (id, mode) in [
        ("annotate_schematic_quietly", Incremental),
        ("force_annotate_all_schematics", ResetAndRenumber),
    ] {
        let fixture = || {
            project(
                vec![unit("R7", 1, 0.0), unit("R?", 1, 10.0)],
                vec![unit("R?", 1, 0.0)],
            )
        };
        let (mut gui, gui_dir) = fixture();
        show_root_tab(&mut gui, &gui_dir);
        let task = gui.update(Message::Annotate(AnnotateMsg::Run(mode)));
        settle_task(&mut gui, task);
        let (mut cli, cli_dir) = fixture();
        show_root_tab(&mut cli, &cli_dir);
        let outcome = run_named(&mut cli, id, &cli_dir.join("a_root.snxsch"));

        let by_menu = (
            root_refs(&gui, &gui_dir),
            held_refs(&gui, &child_path(&gui_dir)),
        );
        let by_name = (
            root_refs(&cli, &cli_dir),
            held_refs(&cli, &child_path(&cli_dir)),
        );
        std::fs::remove_dir_all(&gui_dir).ok();
        std::fs::remove_dir_all(&cli_dir).ok();
        assert!(!changes(&outcome).is_empty(), "{id}: {outcome:?}");
        assert_eq!(by_menu, by_name, "{id}");
    }
}

/// #4201: the Annotate undo value decides the undo grouping of a run alike
/// for the menu and for the named command, a second driver: one group for the
/// project, none (one step per sheet) for the other scope.
#[test]
fn the_menu_run_and_the_named_run_group_their_undo_alike_for_both_scopes() {
    let annotate_groups = |app: &Signex| {
        (app.document_state.undo_groups.values())
            .filter(|group| matches!(group.kind, crate::app::UndoGroupKind::Annotate))
            .map(|group| group.parked.len())
            .collect::<Vec<_>>()
    };
    for (scope, groups) in [
        (AnnotateUndo::Project, vec![1]),
        (AnnotateUndo::PerSheet, vec![]),
    ] {
        let fixture = || {
            project(
                vec![unit("R7", 1, 0.0), unit("R?", 1, 10.0)],
                vec![unit("R?", 1, 0.0)],
            )
        };
        let (mut gui, gui_dir) = fixture();
        gui.document_state.settings.annotate_undo = scope;
        show_root_tab(&mut gui, &gui_dir);
        let task = gui.update(Message::Annotate(AnnotateMsg::Run(ResetAndRenumber)));
        settle_task(&mut gui, task);
        let (mut cli, cli_dir) = fixture();
        cli.document_state.settings.annotate_undo = scope;
        show_root_tab(&mut cli, &cli_dir);
        run_named(
            &mut cli,
            "force_annotate_all_schematics",
            &cli_dir.join("a_root.snxsch"),
        );

        let (by_menu, by_name) = (annotate_groups(&gui), annotate_groups(&cli));
        std::fs::remove_dir_all(&gui_dir).ok();
        std::fs::remove_dir_all(&cli_dir).ok();
        assert_eq!(by_menu, groups, "{scope:?}: the menu run");
        assert_eq!(by_name, groups, "{scope:?}: the named run");
    }
}

/// The named sheet's project is numbered with no sheet in view.
#[test]
fn a_named_run_needs_no_sheet_in_view() {
    let (mut app, dir) = project(vec![unit("R?", 1, 0.0)], vec![]);
    show_root_tab(&mut app, &dir);
    app.document_state.active_path = None;

    let outcome = run_named(
        &mut app,
        "annotate_schematic_quietly",
        &dir.join("a_root.snxsch"),
    );

    let refs = root_refs(&app, &dir);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(changes(&outcome), [triple("a_root.snxsch", "R?", "R1")]);
    assert_eq!(refs, ["R1"]);
}

/// Add the project of `source` to `app`, with its root sheet open in a tab:
/// a second open project, whose folder is `dir`.
fn open_beside(app: &mut Signex, source: &Signex, dir: &Path) {
    let mut other = source.document_state.projects[0].clone();
    other.id = app.document_state.mint_project_id();
    app.document_state.projects.push(other);
    let root = dir.join("a_root.snxsch");
    let sheet = source.document_state.engines[&root].document().clone();
    open_with(&mut app.document_state, &root, sheet);
    show_root_tab(app, dir);
}

/// Bring the tab at `index` to the front.
pub(super) fn show(app: &mut Signex, index: usize) {
    app.document_state.active_tab = index;
    app.document_state.active_path = Some(app.document_state.tabs[index].path.clone());
}

/// Open a sheet of one part `reference` at `path` in a tab, not in view.
pub(super) fn open_in_tab(app: &mut Signex, path: &Path, reference: &str) {
    let sheet = sheet_of(&[], vec![unit(reference, 1, 0.0)]);
    open_with(&mut app.document_state, path, sheet);
    app.document_state.tabs.push(TabInfo {
        title: "loose.snxsch".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind: TabKind::Schematic,
    });
}

/// Two open projects that number differently: a run on a named sheet follows
/// the scheme of that sheet's project, whichever project is in view, and
/// leaves the other project alone.
#[test]
fn a_named_run_numbers_by_the_project_of_the_named_sheet() {
    let cases = [
        (Continuous, PageHundreds, "R101"),
        (PageHundreds, Continuous, "R1"),
    ];
    for id in [
        "annotate_schematic_quietly",
        "force_annotate_all_schematics",
    ] {
        for (first_scheme, named_scheme, written) in cases {
            for in_view in [0, 1] {
                let (mut app, first) = project(vec![unit("R?", 1, 0.0)], vec![]);
                let (source, second) = project(vec![unit("R?", 1, 0.0)], vec![]);
                show_root_tab(&mut app, &first);
                open_beside(&mut app, &source, &second);
                let projects = &mut app.document_state.projects;
                projects[0].data.set_annotate_numbering(first_scheme);
                projects[1].data.set_annotate_numbering(named_scheme);
                show(&mut app, in_view);

                let outcome = run_named(&mut app, id, &second.join("a_root.snxsch"));

                let (first_refs, named_refs) = (root_refs(&app, &first), root_refs(&app, &second));
                std::fs::remove_dir_all(&first).ok();
                std::fs::remove_dir_all(&second).ok();
                let case = format!("{id}, {named_scheme:?}, tab {in_view} in view");
                let change = triple("a_root.snxsch", "R?", written);
                assert_eq!(changes(&outcome), [change], "{case}");
                assert_eq!(named_refs, [written], "{case}");
                assert_eq!(first_refs, ["R?"], "{case}: the other project");
            }
        }
    }
}

/// #4338: a sheet two open projects list is numbered by its tab's project,
/// else by the first that lists it; the preview promises the same number.
#[test]
fn a_sheet_two_projects_list_is_numbered_by_the_project_of_its_tab() {
    for (tab_project, written) in [(Some(1), "R101"), (Some(0), "R1"), (None, "R1")] {
        let (mut app, dir) = project(vec![unit("R?", 1, 0.0)], vec![]);
        let mut second = app.document_state.projects[0].clone();
        second.id = app.document_state.mint_project_id();
        second.path = dir.join("ProjectB.snxprj");
        second.data.set_annotate_numbering(PageHundreds);
        app.document_state.projects.push(second);
        show_root_tab(&mut app, &dir);
        app.document_state.tabs[0].project_id =
            tab_project.map(|index: usize| app.document_state.projects[index].id);
        let promised: Vec<String> = (app.preview_project_annotations().iter())
            .map(|row| row.proposed.clone())
            .collect();

        run_named(
            &mut app,
            "annotate_schematic_quietly",
            &dir.join("a_root.snxsch"),
        );

        let refs = root_refs(&app, &dir);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(refs, [written], "tab of project {tab_project:?}");
        assert_eq!(promised, [written], "tab of project {tab_project:?}");
    }
}

/// A sheet of no project numbers on its own, from 1, while a project that
/// numbers by page is in view.
#[test]
fn a_loose_sheet_is_not_numbered_by_the_project_in_view() {
    let (mut app, dir) = project(vec![unit("R?", 1, 0.0)], vec![]);
    let elsewhere = tempfile::TempDir::new().expect("tempdir");
    let loose = elsewhere.path().join("loose.snxsch");
    app.document_state.projects[0]
        .data
        .set_annotate_numbering(PageHundreds);
    show_root_tab(&mut app, &dir);
    open_in_tab(&mut app, &loose, "R?");

    let outcome = run_named(&mut app, "annotate_schematic_quietly", &loose);

    let refs = root_refs(&app, &dir);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(changes(&outcome), [triple("loose.snxsch", "R?", "R1")]);
    assert_eq!(refs, ["R?"], "the project in view is left alone");
}

#[test]
fn a_named_document_that_is_not_a_sheet_is_refused() {
    let (mut app, dir) = project(vec![unit("R?", 1, 0.0)], vec![]);
    let outcome = run_named(
        &mut app,
        "annotate_schematic_quietly",
        &dir.join("nope.snxsch"),
    );
    let refs = root_refs(&app, &dir);
    std::fs::remove_dir_all(&dir).ok();
    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    assert_eq!(refs, ["R?"], "nothing ran");
}
