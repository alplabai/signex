//! #4408: the wait of a project's board strings for the read of a changed
//! font list always ends. Removing the only font, whose file is gone,
//! starts no read, and its strings end not in the project; a read that
//! lands after a later one owes another read; and a check sent before the
//! read of an added font lands is not complete.

use std::path::Path;
use std::sync::Arc;

use serde_json::json;
use signex_types::pcb_text_face::GlyphMiss;

use super::autosave_project_font_tests::{FAMILY, app, copy_with, drawn, font_file, miss, restore};
use crate::app::command::queries::check_drc_tests::{drc_serial, report};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::project_tab::{ProjectFontRead, ProjectFontsMsg, spare_font};
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};
use crate::keymap::AppCommandId;

fn fonts_message(app: &Signex, msg: ProjectFontsMsg) -> Message {
    let project_id = app.document_state.projects[0].id;
    Message::Project(ProjectMsg::Tab(ProjectTabMsg::Fonts { project_id, msg }))
}

fn settle_task(app: &mut Signex, task: iced::Task<Message>) {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

fn listed_families(app: &Signex) -> usize {
    let data = &app.document_state.projects[0].data;
    data.project_fonts().unwrap_or_default().len()
}

/// Run DRC on the open board: how many strings it found still waiting.
fn pending_after_drc(app: &mut Signex, board: &Path) -> usize {
    let _serial = drc_serial();
    let task = app.handle_pcb_drc_requested();
    settle_task(app, task);
    let done = app.document_state.pcb_drc.done_for(board);
    done.expect("Run DRC reported").report.pending_strings
}

#[test]
fn removing_the_only_font_whose_file_is_gone_ends_not_in_project() {
    let (mut app, board, _dir) = app();
    // Listed under its content's name, but never written to the folder.
    let name = format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(&spare_font('6'))
    );
    let listed = json!([{
        "family": FAMILY,
        "files": [{"path": name, "embedding": "installable"}]
    }]);
    let gone = copy_with(&app, Some(listed));
    restore(&mut app, gone);
    assert_eq!(listed_families(&app), 1, "control: the family is listed");
    assert!(!drawn(&app, &board), "control: its file is gone");

    let removed = ProjectFontsMsg::Removed {
        family: FAMILY.into(),
    };
    let message = fonts_message(&app, removed);
    let task = app.update(message);
    settle_task(&mut app, task);
    assert_eq!(listed_families(&app), 0, "control: the family is removed");
    assert_eq!(miss(&app, &board), Some(GlyphMiss::NotInProject));
    assert_eq!(pending_after_drc(&mut app, &board), 0, "DRC can finish");
}

#[test]
fn a_read_that_lands_after_a_later_one_owes_another_and_settles() {
    let (mut app, board, dir) = app();
    let listed = json!([{
        "family": FAMILY,
        "files": [{"path": font_file(dir.path()), "embedding": "installable"}]
    }]);
    let added = copy_with(&app, Some(listed));
    restore(&mut app, added);
    assert!(drawn(&app, &board), "control: {:?}", miss(&app, &board));

    // The read started for the list before the add lands last.
    let stale = ProjectFontsMsg::FontsRead(Arc::new(ProjectFontRead::default()));
    let message = fonts_message(&app, stale);
    let task = app.update(message);
    settle_task(&mut app, task);
    assert!(drawn(&app, &board), "{:?}", miss(&app, &board));
    assert_eq!(pending_after_drc(&mut app, &board), 0);
    crate::fonts::project_fonts::forget(dir.path());
}

/// #4408 re-review: a font added and undone before its read lands. The
/// read lands on a list now empty that its boards draw nothing from: no
/// read can start for that list, so it counts as read, not as owed.
#[test]
fn a_read_that_lands_on_an_emptied_list_owes_nothing_and_settles() {
    let (mut app, board, _dir) = app();
    let name = format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(&spare_font('6'))
    );
    let added = [(pcb_geom::listed_family(FAMILY), name)]
        .into_iter()
        .collect();
    let read = ProjectFontRead {
        read_for: added,
        ..ProjectFontRead::default()
    };
    let message = fonts_message(&app, ProjectFontsMsg::FontsRead(Arc::new(read)));
    let task = app.update(message);
    settle_task(&mut app, task);
    assert_eq!(listed_families(&app), 0, "control: nothing is listed");
    assert_eq!(miss(&app, &board), Some(GlyphMiss::NotInProject));
    assert_eq!(pending_after_drc(&mut app, &board), 0, "DRC can finish");
}

#[test]
fn a_second_project_in_the_folder_does_not_hold_the_first_ones_strings() {
    let (mut app, board, dir) = app();
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    second.path = dir.path().join("second.snxprj");
    second.data.pcb_file = None;
    app.document_state.projects.push(second);
    let listed = json!([{
        "family": FAMILY,
        "files": [{"path": font_file(dir.path()), "embedding": "installable"}]
    }]);
    let added = copy_with(&app, Some(listed));
    restore(&mut app, added);
    let (is_drawn, why) = (drawn(&app, &board), miss(&app, &board));
    let pending = pending_after_drc(&mut app, &board);
    crate::fonts::project_fonts::forget(dir.path());
    assert!(
        is_drawn,
        "not drawn: {why:?}, DRC pending strings: {pending}"
    );
    assert_eq!(pending, 0);
}

/// #4491 review, the other direction: with a second project open in the
/// folder, a project whose own list changed still waits for the read of
/// it, and its fonts count as read for its current list (what an export
/// waits on) only once that read lands.
#[test]
fn a_project_whose_own_list_changed_waits_for_its_own_read_beside_another() {
    let (mut app, board, dir) = app();
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    second.path = dir.path().join("second.snxprj");
    second.data.pcb_file = None;
    app.document_state.projects.push(second);
    let read_now = |app: &Signex| {
        let project = &app.document_state.projects[0];
        app.document_state
            .project_fonts_read_for_current_list(project)
    };
    assert!(
        read_now(&app),
        "control: a project listing no fonts is read"
    );
    let file = font_file(dir.path());
    let listed = json!([{
        "family": FAMILY,
        "files": [{"path": file, "embedding": "installable"}]
    }]);
    let copy = copy_with(&app, Some(listed));
    restore(&mut app, copy);
    assert!(drawn(&app, &board), "control: {:?}", miss(&app, &board));
    assert!(read_now(&app), "control: the first list is read");

    // A second family joins the first project's list.
    let more = json!([
        {"family": FAMILY, "files": [{"path": file, "embedding": "installable"}]},
        {"family": "Other Sans", "files": [{"path": "assets/fonts/other.ttf", "embedding": "installable"}]}
    ]);
    let changed = copy_with(&app, Some(more));
    let path = app.document_state.projects[0].path.clone();
    assert!(app.restore_project_copy(&path, changed));
    // The read of the new list is started and held.
    let held = app.update(Message::noop());
    assert_eq!(listed_families(&app), 2, "control: the family is listed");
    assert!(!read_now(&app), "the read of the new list is still out");
    assert!(!drawn(&app, &board), "the string waits for the read");
    assert_eq!(miss(&app, &board), Some(GlyphMiss::FontsLoading));

    settle_task(&mut app, held);
    let _task = app.update(Message::noop());
    let (is_drawn, why) = (drawn(&app, &board), miss(&app, &board));
    let is_read = read_now(&app);
    crate::fonts::project_fonts::forget(dir.path());
    assert!(is_drawn, "not drawn: {why:?}");
    assert!(is_read, "the read of the current list landed");
}

#[test]
fn a_check_before_the_read_of_an_added_font_lands_is_not_complete() {
    let (mut app, board, dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    let source = outside.path().join("Robot6.ttf");
    std::fs::write(&source, spare_font('6')).expect("the font file");
    let operands = [
        format!("document={}", app.document_state.projects[0].path.display()),
        format!("path={}", source.display()),
    ];
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let command = AppCommandId::new("project_add_font").expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, copy) = app.run_operands(&command, &args);
    assert!(
        matches!(outcome, CommandOutcome::Deferred { .. }),
        "{outcome:?}"
    );

    // The copy lands and lists the family; the read it starts is held.
    let landed = crate::task_driver::TaskDriver::new()
        .outputs(copy)
        .expect("the copy lands");
    let mut reads = Vec::new();
    for message in landed {
        reads.push(app.update(message));
    }
    assert_eq!(listed_families(&app), 1, "control: the family is listed");

    {
        let _serial = drc_serial();
        let answer = report(&mut app, &board, &[]);
        assert_eq!(answer["incomplete"], true, "{answer}");
        let done = app.document_state.pcb_drc.done_for(&board);
        let run = &done.expect("the check landed as the board's run").report;
        assert_eq!(run.pending_strings, 1);
        assert!(!signex_drc::findings::run_is_complete(run));
    }

    for read in reads {
        settle_task(&mut app, read);
    }
    assert!(drawn(&app, &board), "{:?}", miss(&app, &board));
    crate::fonts::project_fonts::forget(dir.path());
}
