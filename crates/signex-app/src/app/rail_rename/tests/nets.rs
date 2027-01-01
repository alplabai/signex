//! #4071: a rename that joins or splits nets goes through as one undo step
//! and says so in Messages; a plain one says nothing. Each case renames to a
//! name of its own, as Messages is shared by the tests of a process.

use std::path::PathBuf;

use signex_net::join_cases::label_port_join::{CHILD, GND, PWR1, PWR2, Project, TOP, one_sheet};
use signex_net::join_cases::rail_names::{OTHER, RAIL, bus_member, pin_bound_to_port, two_names};
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::{rename_port, select, value, write_sheet};
use crate::app::agent::RequestMessages;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::test_scope::OwnLines;

/// `project` written into `dir`, its `sheets` the declared pages (the first
/// the root), with `shown` open and its port `port` selected.
fn open(
    dir: &tempfile::TempDir,
    project: &Project,
    sheets: &[&str],
    (shown, port): (&str, Uuid),
) -> (Signex, PathBuf) {
    let _ = crate::diagnostics::init_logging();
    for (key, sheet) in &project.sheets {
        write_sheet(&dir.path().join(key.as_str()), sheet.clone());
    }
    let mut app = app_workspace(&dir.path().to_string_lossy(), sheets);
    let shown = dir.path().join(shown);
    assert!(app.open_or_focus_sheet_path(shown.clone()));
    select(&mut app, port);
    (app, shown)
}

/// `sheet` as the one page of a project, its port `PWR1` selected.
fn open_page(dir: &tempfile::TempDir, sheet: SchematicSheet) -> (Signex, PathBuf) {
    let project = Project::of_pages(vec![(TOP, sheet)]);
    open(dir, &project, &[TOP], (TOP, PWR1))
}

/// What the `caught` lines say about the nets of the rename to `new`,
/// without Fluent's isolation marks.
fn said(caught: &OwnLines, new: &str) -> Vec<String> {
    let head = format!("to {new}");
    let words = ["joined", "split"];
    (caught.messages().into_iter())
        .map(|message| message.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|text| text.contains(&head) && words.iter().any(|word| text.contains(word)))
        .collect()
}

#[test]
fn a_rename_onto_a_local_labels_name_says_which_nets_it_joined() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top) = open_page(&dir, two_names());

    // The comparison is written by `update`, on this thread.
    let caught = OwnLines::begin();
    rename_port(&mut app, PWR1, OTHER);

    assert_eq!(value(&app, &top, PWR1), OTHER, "the rename goes through");
    let said = said(&caught, OTHER);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("joined nets that were separate: "),
        "{said:?}"
    );
    assert!(
        said[0].contains(RAIL) && said[0].contains(OTHER),
        "{said:?}"
    );

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(value(&app, &top, PWR1), RAIL);
    assert!(!app.document_state.engines[&top].can_undo(), "one step");
}

/// The other rail's port is on another sheet, which is not open.
#[test]
fn a_rename_onto_another_rails_name_says_which_nets_it_joined() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut other = signex_net::join_cases::label_port_join::port_sheet();
    for port in other.symbols.iter_mut().filter(|s| s.uuid == PWR2) {
        port.value = "VBUS_4071".into();
    }
    let project = Project::of_pages(vec![(TOP, one_sheet()), (CHILD, other)]);
    let (mut app, _top) = open(&dir, &project, &[TOP, CHILD], (TOP, PWR1));

    // The comparison is written by `update`, on this thread.
    let caught = OwnLines::begin();
    rename_port(&mut app, PWR1, "VBUS_4071");

    let said = said(&caught, "VBUS_4071");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("joined") && said[0].contains(GND),
        "{said:?}"
    );
}

#[test]
fn a_plain_rename_says_nothing_about_nets() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top) = open_page(&dir, one_sheet());

    // The comparison is written by `update`, on this thread.
    let caught = OwnLines::begin();
    rename_port(&mut app, PWR1, "PLAIN_4071");

    assert_eq!(value(&app, &top, PWR1), "PLAIN_4071");
    assert_eq!(said(&caught, "PLAIN_4071"), Vec::<String>::new());
}

/// The child's Port is renamed with the rail; the sheet pin above it and the
/// sheet entry beside it are named as what stayed behind.
#[test]
fn a_rename_that_leaves_a_sheet_pin_behind_says_which_net_it_split() {
    for (with_entry, new, left) in [
        (
            true,
            "ENTRY_4071",
            "Still named GND: sheet entry GND on ch.snxsch, sheet pin GND on top.snxsch.",
        ),
        (
            false,
            "PIN_4071",
            "Still named GND: sheet pin GND on top.snxsch.",
        ),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let project = pin_bound_to_port(with_entry);
        let (mut app, top) = open(&dir, &project, &[TOP, CHILD], (TOP, PWR2));

        // The comparison is written by `update`, on this thread.
        let caught = OwnLines::begin();
        rename_port(&mut app, PWR2, new);

        assert_eq!(value(&app, &top, PWR2), new, "the rename goes through");
        let said = said(&caught, new);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("split a net: GND is now "), "{said:?}");
        assert!(said[0].ends_with(left), "{said:?}");

        let _ = app.update(Message::Edit(EditMsg::Undo));
        assert_eq!(value(&app, &top, PWR2), GND);
    }
}

/// The rail reaches the top sheet through the member GND of a bus.
#[test]
fn a_rename_that_takes_a_wire_off_its_bus_member_says_which_net_it_split() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _child) = open(&dir, &bus_member(), &[TOP, CHILD], (CHILD, PWR1));

    // The comparison is written by `update`, on this thread.
    let caught = OwnLines::begin();
    rename_port(&mut app, PWR1, "BUS_4071");

    let said = said(&caught, "BUS_4071");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("split a net: GND is now "), "{said:?}");
    assert!(
        said[0].ends_with("Still named GND: label GND on top.snxsch."),
        "{said:?}"
    );
}

/// A sheet that is placed but not on disk may hold a part of either net.
#[test]
fn a_rename_with_a_missing_sheet_says_what_was_not_checked() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut project = pin_bound_to_port(true);
    project.sheets.retain(|key, _| key.as_str() == TOP);
    let (mut app, top) = open(&dir, &project, &[TOP], (TOP, PWR2));

    // The comparison is written by `update`, on this thread.
    let caught = OwnLines::begin();
    rename_port(&mut app, PWR2, "MISSING_4071");

    assert_eq!(value(&app, &top, PWR2), "MISSING_4071");
    let said = said(&caught, "MISSING_4071");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].ends_with("they were not read: ch.snxsch."),
        "{said:?}"
    );
}

/// A loose sheet is compared too.
#[test]
fn a_rename_on_a_loose_sheet_says_which_nets_it_joined() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut sheet = two_names();
    for label in &mut sheet.labels {
        label.text = "LOOSE_4071".into();
    }
    let (mut app, _top) = open_page(&dir, sheet);
    app.document_state.projects.clear();

    // The comparison is written by `update`, on this thread.
    let caught = OwnLines::begin();
    rename_port(&mut app, PWR1, "LOOSE_4071");

    let said = said(&caught, "LOOSE_4071");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("joined") && said[0].contains(RAIL),
        "{said:?}"
    );
}

/// A client's answer carries the Messages lines its request caused, so the
/// warning is in it too.
#[test]
fn a_request_that_renames_a_rail_answers_with_the_warning() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut sheet = two_names();
    for label in &mut sheet.labels {
        label.text = "ANSWER_4071".into();
    }
    let (mut app, _top) = open_page(&dir, sheet);

    let request = RequestMessages::begin();
    rename_port(&mut app, PWR1, "ANSWER_4071");
    let answer = request.finish();

    let warnings: Vec<_> = (answer.iter())
        .filter(|line| line.message.contains("joined nets that were separate"))
        .collect();
    assert_eq!(warnings.len(), 1, "{answer:?}");
}
