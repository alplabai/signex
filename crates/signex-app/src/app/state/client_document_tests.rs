//! Which document a command client may act on, close and open. The project
//! `P` holds the sheets `a` and `b`; `loose` is open and in no project.

use std::path::{Path, PathBuf};

use super::{PersonHolds, check_client_close, check_plain_path, check_unnamed_document};
use crate::app::Signex;
use crate::app::agent::tests::app_at_work;
use crate::app::command::queries::tests::{path, sheet};
use crate::app::document::DocumentKey;
use crate::app::document_ids::{DocumentEntry, DocumentTarget};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;

const SHEET: &str = "a.snxsch";
const LOOSE: &str = "loose.snxsch";

fn scene() -> Signex {
    let mut app = app_at_work();
    add_sheet_with(&mut app, &path(LOOSE), sheet(0x4326));
    app
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

fn for_client(
    app: &Signex,
    path: &Path,
    may_name_project_file: bool,
) -> Result<DocumentEntry, String> {
    let target = DocumentTarget::Path(text(path));
    (app.document_state).document_for_client(&app.call_context(()), &target, may_name_project_file)
}

fn opened(app: &Signex, text: &str) -> Result<PathBuf, String> {
    (app.document_state).client_open_path(&app.call_context(()), text)
}

#[test]
fn a_call_without_a_document_goes_on_only_where_it_may_leave_it_out() {
    assert_eq!(check_unnamed_document("list_documents", true), Ok(()));
    assert_eq!(
        check_unnamed_document("color_net", false),
        Err(
            "`color_net` needs an explicit `document`: an agent never acts on the person's active one"
                .to_string()
        )
    );
}

/// The loose sheet and the project's own file are resolved and then refused:
/// neither belongs to an open project.
#[test]
fn a_client_acts_on_a_document_of_an_open_project() {
    let app = scene();
    let entry = for_client(&app, &path(SHEET), false).expect("the project lists it");
    assert_eq!(entry.key, Some(DocumentKey::Schematic(path(SHEET))));

    let project = app.document_state.projects[0].path.clone();
    for (refused, name) in [(path(LOOSE), "loose"), (project, "P")] {
        let why = for_client(&app, &refused, false).expect_err("it is in no project");
        assert_eq!(
            why,
            format!("{name} is not part of a project open in this app")
        );
    }
    let why = for_client(&app, &path("none.snxsch"), false).expect_err("nothing is there");
    assert!(
        why.starts_with("not an open or referenced document"),
        "{why}"
    );
}

/// Naming the project file opens no way to a loose sheet.
#[test]
fn a_command_that_may_name_the_project_file_takes_no_loose_sheet() {
    let app = scene();
    let project = &app.document_state.projects[0];
    let entry = for_client(&app, &project.path, true).expect("the command may name it");
    assert_eq!(entry.key, Some(DocumentKey::Project(project.id)));
    for_client(&app, &path(LOOSE), true).expect_err("a loose sheet");
}

/// One hold is added at a time, the later ones first, so each refusal is
/// seen to come before the ones below it.
#[test]
fn a_client_close_is_refused_for_what_the_person_has_in_this_order() {
    let app = scene();
    let mut entry = for_client(&app, &path(SHEET), false).expect("the project lists it");
    let name = entry.name.clone();
    let key = entry.key.clone();
    let other = DocumentKey::Schematic(path("b.snxsch"));
    let mut person = PersonHolds {
        front: Some(&other),
        ..PersonHolds::default()
    };
    assert_eq!(check_client_close(&entry, &person), Ok(()));

    person.has_timing_draft = true;
    assert_eq!(
        check_client_close(&entry, &person),
        Err(format!(
            "{name} holds the person's pending timing source draft; it stays open until they commit or drop it"
        ))
    );
    person.has_page_drafts = true;
    assert_eq!(
        check_client_close(&entry, &person),
        Err("the person is editing this sheet's title block or page settings".to_string())
    );
    entry.open_in_window = true;
    assert_eq!(
        check_client_close(&entry, &person),
        Err(format!(
            "{name} is open in a window of its own; closing it would close that window"
        ))
    );
    person.front = key.as_ref();
    assert_eq!(
        check_client_close(&entry, &person),
        Err(format!(
            "{name} is the person's active document; closing it would move their tab"
        ))
    );
}

/// A document that is not loaded has no key; with no tab in front it is not
/// taken for the person's.
#[test]
fn a_document_without_a_key_is_not_the_one_in_front() {
    let app = scene();
    let mut entry = for_client(&app, &path(SHEET), false).expect("the project lists it");
    entry.key = None;
    assert_eq!(check_client_close(&entry, &PersonHolds::default()), Ok(()));
}

#[test]
fn a_client_opens_a_path_without_dot_segments() {
    for plain in ["/w/a.snxsch", "/w/.hidden/a..b.snxsch", r"C:\w\a.snxsch"] {
        assert_eq!(check_plain_path(plain), Ok(()), "{plain}");
    }
    for spelled in ["/w/../a.snxsch", "/w/./a.snxsch", r"C:\w\..\a.snxsch", ".."] {
        assert_eq!(
            check_plain_path(spelled),
            Err(format!(
                "`path` {spelled} holds a `.` or `..` segment: name the file by its plain path"
            ))
        );
    }
}

#[test]
fn a_client_opens_a_sheet_or_a_board_of_an_open_project_only() {
    let app = scene();
    assert_eq!(opened(&app, &text(&path(SHEET))), Ok(path(SHEET)));

    let id = "00000000-0000-4000-8000-000000000064";
    for no_path in [SHEET, id] {
        assert_eq!(
            opened(&app, no_path),
            Err(format!("`path` {no_path} is not an absolute file path"))
        );
    }
    let project = app.document_state.projects[0].path.clone();
    for (refused, why) in [
        (path(LOOSE), " is not part of a project open in this app"),
        (project, " is not part of a project open in this app"),
        (
            path("plan.snxblk"),
            " is not a sheet or a board: a command client opens only those",
        ),
    ] {
        let said = opened(&app, &text(&refused)).expect_err("a client may not open it");
        assert!(said.ends_with(why), "{said}");
    }
}
