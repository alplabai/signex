//! Whose project a run follows when it starts from the window, and for a
//! sheet in a project's folder that the project does not list
//! (`annotated_project`).
//!
//! `loose.snxsch` sits beside the project's open `a_root.snxsch`, which
//! places the closed `z_child.snxsch`. The project numbers by page, so a
//! sheet numbered on its own (`R1`) is told apart from one of the project.

use std::path::{Path, PathBuf};

use signex_engine::AnnotateMode::Incremental;
use signex_i18n::RenderTranslatable;
use signex_types::designator::NumberingScheme::{PageHundreds, SheetPrefix};
use signex_types::format::SnxSchematic;
use signex_types::schematic::Symbol;

use super::annotate_command_tests::{
    changes, held_refs, open_in_tab, run_named, show, show_root_tab, triple,
};
use super::annotate_tests::{child_path, notice_detail, project, root_refs, sheet_of, unit};
use super::annotated_project::dialog_project;
use crate::app::command::CommandOutcome;
use crate::app::path_ops::settle_task;
use crate::app::{AnnotateMsg, Message, Signex};

const QUIETLY: &str = "annotate_schematic_quietly";

/// The project numbering by page, with `loose.snxsch` in view.
fn scratch_beside_project(loose_reference: &str) -> (Signex, PathBuf, PathBuf) {
    let (mut app, dir) = project(vec![unit("R?", 1, 0.0)], vec![unit("R?", 1, 0.0)]);
    let data = &mut app.document_state.projects[0].data;
    data.set_annotate_numbering(PageHundreds);
    let loose = dir.join("loose.snxsch");
    show_root_tab(&mut app, &dir);
    open_in_tab(&mut app, &loose, loose_reference);
    show(&mut app, 1);
    (app, dir, loose)
}

/// The closed page places `loose.snxsch`.
fn place_from_closed_page(dir: &Path) {
    let sheet = sheet_of(&["loose.snxsch"], vec![unit("R?", 1, 0.0)]);
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(child_path(dir), text).expect("write the page");
}

/// Accept Changes of the dialog, or the menu's quiet run.
fn run_from_window(app: &mut Signex) {
    let task = app.update(Message::Annotate(AnnotateMsg::Run(Incremental)));
    settle_task(app, task);
}

/// The preview's changing rows as (sheet title, new).
fn promised(app: &Signex) -> Vec<(String, String)> {
    let rows = app.preview_project_annotations().into_iter();
    rows.filter(|row| row.current != row.proposed)
        .map(|row| (row.sheet, row.proposed))
        .collect()
}

fn load_preview(app: &mut Signex) {
    app.ui_state.annotate_dialog_open = true;
    let task = app.refresh_annotate_preview();
    settle_task(app, task);
}

/// Two open projects list the root sheet; it is in the tab of the second.
fn root_in_tab_of_second(symbols: Vec<Symbol>) -> (Signex, PathBuf) {
    let (mut app, dir) = project(symbols, vec![]);
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    second.path = dir.join("ProjectB.snxprj");
    show_root_tab(&mut app, &dir);
    app.document_state.tabs[0].project_id = Some(second.id);
    app.document_state.projects.push(second);
    (app, dir)
}

/// #4338, for a run from the window.
#[test]
fn a_run_from_the_window_numbers_by_the_project_of_the_tab() {
    let (mut app, dir) = root_in_tab_of_second(vec![unit("R?", 1, 0.0)]);
    let second = &mut app.document_state.projects[1].data;
    second.set_annotate_numbering(PageHundreds);

    run_from_window(&mut app);

    let refs = root_refs(&app, &dir);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(refs, ["R101"]);
}

/// `PWR` is a sheet prefix in the second project only, where it goes with the
/// number; the first would leave `PWR?`.
#[test]
fn reset_duplicates_reads_the_prefixes_of_the_project_of_the_tab() {
    let twice = vec![unit("PWR_R5", 1, 0.0), unit("PWR_R5", 1, 10.0)];
    let (mut app, dir) = root_in_tab_of_second(twice);
    let second = &mut app.document_state.projects[1].data;
    second.set_annotate_numbering(SheetPrefix);
    second
        .set_sheet_prefix("a_root.snxsch", "PWR")
        .expect("a prefix");

    let task = app.handle_reset_duplicate_designators();
    settle_task(&mut app, task);

    let refs = root_refs(&app, &dir);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(refs, ["R?", "R?"]);
}

/// The closed page is read and does not place the scratch sheet, so that is
/// numbered on its own, from the window and by name, as its preview says.
#[test]
fn a_scratch_sheet_beside_a_closed_page_is_numbered_on_its_own() {
    for from_window in [true, false] {
        let (mut app, dir, loose) = scratch_beside_project("R?");
        let rows = promised(&app);

        if from_window {
            run_from_window(&mut app);
        } else {
            let outcome = run_named(&mut app, QUIETLY, &loose);
            assert_eq!(changes(&outcome), [triple("loose.snxsch", "R?", "R1")]);
        }

        let (scratch, root) = (held_refs(&app, &loose), root_refs(&app, &dir));
        let page_is_held = app.document_state.engines.contains_key(&child_path(&dir));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(scratch, ["R1"], "from the window: {from_window}");
        assert_eq!(rows, [("loose.snxsch".to_string(), "R1".to_string())]);
        assert_eq!(root, ["R?"], "the project is left alone");
        assert!(!page_is_held, "so is its closed page");
    }
}

/// The closed page places the sheet, so the run is the one on the project's
/// root sheet: all three sheets, by the project's scheme.
#[test]
fn a_sheet_only_a_closed_page_places_is_numbered_with_the_project() {
    let run_on = |named: &str| {
        let (mut app, dir, _) = scratch_beside_project("R?");
        place_from_closed_page(&dir);
        let outcome = run_named(&mut app, QUIETLY, &dir.join(named));
        std::fs::remove_dir_all(&dir).ok();
        changes(&outcome)
    };

    let by_sheet = run_on("loose.snxsch");

    assert_eq!(by_sheet, run_on("a_root.snxsch"));
    let sheets: Vec<&str> = by_sheet.iter().map(|(sheet, ..)| sheet.as_str()).collect();
    assert_eq!(sheets, ["a_root.snxsch", "loose.snxsch", "z_child.snxsch"]);
    assert!(
        by_sheet.iter().all(|(_, _, new)| new != "R1"),
        "by page: {by_sheet:?}"
    );
}

/// The preview decides as the run does, and the dialog's fields follow it.
#[test]
fn the_dialog_shows_the_project_whose_closed_page_places_the_sheet() {
    let (mut app, dir, loose) = scratch_beside_project("R?");
    place_from_closed_page(&dir);
    let rows = promised(&app);
    load_preview(&mut app);
    let shown = dialog_project(&app).map(|project| project.id);

    run_from_window(&mut app);

    let numbered = held_refs(&app, &loose);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(shown, Some(app.document_state.projects[0].id));
    let of_loose = rows.iter().find(|(sheet, _)| sheet == "loose.snxsch");
    let (_, new) = of_loose.expect("the sheet has a row");
    assert_eq!(numbered, std::slice::from_ref(new));
    assert_ne!(new, "R1", "by page");
}

/// Nobody can tell whether the unreadable page places the sheet: the run and
/// its preview say so, name the page, and nothing is changed.
#[test]
fn a_closed_page_that_cannot_be_read_refuses_the_run_and_is_named() {
    let (mut app, dir, loose) = scratch_beside_project("R?");
    std::fs::write(child_path(&dir), "not a sheet").expect("write the page");
    load_preview(&mut app);
    let preview = &app.ui_state.annotate_preview;
    let (rows, shown) = (
        preview.entries.len(),
        preview.undecided().map(str::to_owned),
    );

    let outcome = run_named(&mut app, QUIETLY, &loose);
    let from_command = match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("the run is refused: {other:?}"),
    };
    app.document_view.error_notice = None;
    run_from_window(&mut app);
    let from_window = notice_detail(&app);

    let kept = (held_refs(&app, &loose), root_refs(&app, &dir));
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(rows, 0, "no row");
    for line in [shown.unwrap_or_default(), from_command, from_window] {
        for words in [&loose, &child_path(&dir)] {
            assert!(line.contains(&words.display().to_string()), "{line}");
        }
        assert!(line.contains("'ProjectA'"), "{line}");
    }
    let same = || vec!["R?".to_string()];
    assert_eq!(kept, (same(), same()), "nothing was changed");
}
