//! #3097, mockup row 198: a failing Measurement opens an Issue on its own.
//! A compile that lands writes the Issue after it as one edit (unsaved,
//! written on Save, taken back by Undo), once per Measurement, and not
//! into the block the cursor is in.

use iced::widget::text_editor::{Action, Edit};
use signex_notebook::{BlockId, IsoDate};

use super::NotebookMsg;
use super::failing::issues_to_write;
use super::tests::{app_with_notebook, body, is_dirty, notebook_file, send};

/// A notebook whose one Measurement fails: VBUS 4.70 V under 5.00 V −5 %.
const FAILING: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Bench\n\
    #measurement(id: \"MEAS-1.1\", title: [Rails], rows: ((net(\"VBUS\"), 5.00, 5%, 4.70),), unit: \"V\")\n";

fn issues_in(text: &str) -> usize {
    text.matches("#issue(").count()
}

fn undo(id: crate::app::state::ProjectId) -> NotebookMsg {
    NotebookMsg::TextActed {
        project_id: id,
        action: Action::Edit(Edit::Undo),
    }
}

#[test]
fn a_failing_measurement_gets_one_issue_written_on_save() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), FAILING);
    let typed = body(&app, id);
    assert_eq!(issues_in(&typed), 1, "{typed}");
    assert!(typed.contains("from: \"MEAS-1.1\""), "{typed}");
    assert!(typed.contains("title: \"VBUS below limit\""), "{typed}");
    assert!(typed.contains("target: (net(\"VBUS\"),)"), "{typed}");
    let measurement = typed.find("#measurement(").expect("the measurement");
    let issue = typed.find("#issue(").expect("the issue");
    assert!(measurement < issue, "written after it");
    assert!(is_dirty(&app, id), "an edit, not yet saved");
    assert_eq!(
        std::fs::read_to_string(notebook_file(dir.path())).unwrap(),
        FAILING,
        "nothing written before Save"
    );
    send(&mut app, NotebookMsg::SavePressed { project_id: id });
    let saved = std::fs::read_to_string(notebook_file(dir.path())).unwrap();
    assert_eq!(issues_in(&saved), 1, "{saved}");
    assert!(!is_dirty(&app, id));
}

#[test]
fn undo_takes_the_issue_back_and_no_second_one_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), FAILING);
    assert_eq!(issues_in(&body(&app, id)), 1);
    send(&mut app, undo(id));
    let undone = body(&app, id);
    assert_eq!(issues_in(&undone), 0, "{undone}");
    assert!(!is_dirty(&app, id), "back to the file");
    send(
        &mut app,
        NotebookMsg::TextActed {
            project_id: id,
            action: super::edit::typed('x'),
        },
    );
    let typed = body(&app, id);
    assert_eq!(
        issues_in(&typed),
        0,
        "opened once while the tab is held: {typed}"
    );
}

#[test]
fn the_block_the_cursor_is_in_and_one_opened_before_are_left() {
    let text = FAILING;
    let today = IsoDate::parse("2026-11-27").expect("a date");
    let title = |_: &signex_notebook::Annotation| "VBUS below limit".to_string();
    let block_line = 6;
    assert!(
        issues_to_write(text, block_line, &[], today, title).is_none(),
        "the cursor is in the block"
    );
    let (written, opened) =
        issues_to_write(text, block_line - 1, &[], today, title).expect("the cursor left it");
    assert_eq!(issues_in(&written), 1);
    let measurement = BlockId::parse("MEAS-1.1").expect("an id");
    assert_eq!(opened[0].0, measurement);
    assert!(
        issues_to_write(text, 1, &[measurement], today, title).is_none(),
        "opened before"
    );
}

#[test]
fn a_failing_measurement_in_a_chapter_is_left_until_the_chapter_is_open() {
    let dir = tempfile::tempdir().unwrap();
    let chapter = dir
        .path()
        .join("notebook")
        .join("chapters")
        .join("bench.snxnbk");
    std::fs::create_dir_all(chapter.parent().expect("a folder")).expect("the folder");
    let failing_chapter = "+++\nformat = \"snxnbk/1\"\n+++\n\
        #measurement(id: \"MEAS-2.1\", rows: ((net(\"VBUS\"), 5.00, 5%, 4.70),), unit: \"V\")\n";
    std::fs::write(&chapter, failing_chapter).expect("the chapter");
    let main = "+++\nformat = \"snxnbk/1\"\n+++\n\
        #import \"@signex/notebook:0.1.0\": *\n\
        = Bench\n\
        #include \"chapters/bench.snxnbk\"\n";
    let (app, id) = app_with_notebook(dir.path(), main);
    assert_eq!(issues_in(&body(&app, id)), 0, "{}", body(&app, id));
    assert!(!is_dirty(&app, id));
    assert_eq!(std::fs::read_to_string(&chapter).unwrap(), failing_chapter);
}
