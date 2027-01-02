//! #2944: the library row commands. Each writes through the browser's own
//! path, so the row it answers is the row on disk afterwards; a library that
//! is read-only, a part it has not, a table being renamed, a stale revision
//! and an invalid field are refused with data and write nothing.

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_i18n::RenderTranslatable;
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::{
    ComponentRow, InternalPn, LibraryAdapter, LifecycleState, ParamValue, PrimitiveRef, RowId,
};
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::library::component_preview::test_row;
use crate::library::messages::LibraryMessage;
use crate::task_driver::TaskDriver;

/// A library at `path` with a resistor `R-1` and a capacitor `C-1`; its id.
fn library_on_disk(path: &Path) -> Uuid {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: "parts".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    let adapter = LocalGitAdapter::init(path, manifest, options).expect("init library");
    for (table, pn, mpn) in [("R", "R-1", "RC0603-10K"), ("C", "C-1", "CL10-100N")] {
        let mut row = test_row();
        row.row_id = Uuid::now_v7();
        row.internal_pn = InternalPn::new(pn);
        row.primary_mpn.mpn = mpn.into();
        row.symbol_ref = PrimitiveRef::new(adapter.library_id(), Uuid::now_v7());
        row.symbol_version = "0.0.1".into();
        adapter.insert_row(table, row, "seed").expect("insert row");
    }
    adapter.library_id()
}

/// An app with the library mounted (read-only when asked), the library's
/// `.snxlib` and its id.
fn mounted(dir: &tempfile::TempDir, read_only: bool) -> (Signex, PathBuf, Uuid) {
    let root = dir.path().join("parts.snxlib");
    let id = library_on_disk(&root);
    let (mut app, _boot) = Signex::new();
    app.library.pending_mounts.clear();
    if read_only {
        app.library
            .open_library_read_only(root.clone())
            .expect("mount read-only");
    } else {
        app.library.open_library(root.clone()).expect("mount");
    }
    (app, root, id)
}

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    TaskDriver::new().settle(app, task).expect("settles");
}

/// Run `id` with `operands` as a headless run does, its tasks driven: the
/// outcome is the answer once the write has landed.
fn headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    settle(app, task);
    outcome
}

fn answer(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The row `pn` as the library file holds it, read through a fresh adapter.
fn on_disk(root: &Path, table: &str, id: &str) -> ComponentRow {
    let id = RowId::from_uuid(Uuid::parse_str(id).expect("a row id"));
    LocalGitAdapter::open(root)
        .expect("opens")
        .read_row(table, id)
        .expect("the row is on disk")
}

/// The id and revision `query_library` answers for `part`.
fn queried(app: &mut Signex, library: &str, part: &str) -> (String, u64) {
    let found = answer(headless(
        app,
        "query_library",
        &[library, &format!("part={part}")],
    ));
    let row = &found["rows"][0];
    (
        row["id"].as_str().expect("an id").to_string(),
        row["revision"].as_u64().expect("a revision"),
    )
}

/// The `library=<id>` operand.
fn named(id: Uuid) -> String {
    format!("library={id}")
}

#[test]
fn set_row_answers_the_row_after_the_edit_and_it_is_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let library = named(id);
    let set = answer(headless(
        &mut app,
        "library_set_row",
        &[
            library.as_str(),
            "part=R-1",
            "field=description",
            "value=10k 0603",
        ],
    ));
    // The shape `query_library` answers, holding the one row.
    assert_eq!(set["library"]["id"], id.to_string());
    assert_eq!(set["library"]["name"], "parts");
    assert_eq!(set["count"], 1);
    let row = &set["rows"][0];
    assert_eq!(row["internal_pn"], "R-1");
    assert_eq!(row["table"], "R");
    assert_eq!(row["description"], "10k 0603");
    assert_eq!(row["mpn"], "RC0603-10K");
    let stored = on_disk(&root, "R", row["id"].as_str().unwrap());
    assert_eq!(stored.description, "10k 0603");
    assert_eq!(stored.server_revision, row["revision"].as_u64());
    // The cache shows it too, so the next command starts from the same row.
    let again = answer(headless(
        &mut app,
        "query_library",
        &[library.as_str(), "part=R-1"],
    ));
    assert_eq!(again["rows"][0], *row);
}

/// #4077: `library_set_row` takes the library by its own name (`parts`),
/// which no path of it spells, when one open library has it. With a second
/// library of that name it is refused with both ids and writes nothing; an
/// id still names each.
#[test]
fn set_row_takes_a_library_by_its_own_name() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let set = |value: &str| format!("value={value}");
    let by_name = set("by name");
    let operands = ["library=parts", "part=R-1", "field=description"];
    let written = answer(headless(
        &mut app,
        "library_set_row",
        &[operands[0], operands[1], operands[2], &by_name],
    ));
    assert_eq!(written["library"]["id"], id.to_string(), "{written}");
    let row_id = written["rows"][0]["id"]
        .as_str()
        .expect("an id")
        .to_string();
    assert_eq!(on_disk(&root, "R", &row_id).description, "by name");

    let other = tempfile::tempdir().unwrap();
    let second = other.path().join("parts.snxlib");
    let second_id = library_on_disk(&second);
    app.library
        .open_library(second.clone())
        .expect("mount the second");
    let twice = set("twice");
    let why = refusal(headless(
        &mut app,
        "library_set_row",
        &[operands[0], operands[1], operands[2], &twice],
    ));
    assert!(why.contains("several libraries are named `parts`"), "{why}");
    assert!(why.contains(&id.to_string()), "{why}");
    assert!(why.contains(&second_id.to_string()), "{why}");
    for path in [&root, &second] {
        let rows = (LocalGitAdapter::open(path).expect("opens"))
            .read_table("R")
            .expect("table");
        assert!(
            rows.iter().all(|row| row.description != "twice"),
            "written to {}",
            path.display()
        );
    }

    let library = named(second_id);
    let by_id = set("by id");
    let written = answer(headless(
        &mut app,
        "library_set_row",
        &[library.as_str(), operands[1], operands[2], &by_id],
    ));
    assert_eq!(written["library"]["id"], second_id.to_string());
    assert_eq!(on_disk(&root, "R", &row_id).description, "by name");
}

#[test]
fn set_row_sets_the_part_number_the_class_and_a_parameter() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let library = named(id);
    let renamed = answer(headless(
        &mut app,
        "library_set_row",
        &[
            library.as_str(),
            "part=R-1",
            "field=internal_pn",
            "value=R-100",
        ],
    ));
    let row_id = renamed["rows"][0]["id"].as_str().unwrap().to_string();
    // The row is now named by its new part number, and by its id.
    let classed = answer(headless(
        &mut app,
        "library_set_row",
        &[
            library.as_str(),
            "part=R-100",
            "field=class",
            "value=resistor",
        ],
    ));
    assert_eq!(classed["rows"][0]["class"], "resistor");
    let tolerance = answer(headless(
        &mut app,
        "library_set_row",
        &[
            library.as_str(),
            &format!("part={row_id}"),
            "field=parameters.Tolerance",
            "value=1%",
        ],
    ));
    assert_eq!(
        tolerance["rows"][0]["parameters"]["Tolerance"]["value"],
        "1%"
    );
    let stored = on_disk(&root, "R", &row_id);
    assert_eq!(stored.internal_pn.as_str(), "R-100");
    assert_eq!(stored.class.as_str(), "resistor");
    assert_eq!(
        stored.parameters.get("Tolerance"),
        Some(&ParamValue::Text("1%".into()))
    );
}

#[test]
fn set_state_and_set_part_answer_the_row_and_write_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let library = named(id);
    let state = answer(headless(
        &mut app,
        "library_set_state",
        &[library.as_str(), "part=R-1", "state=released"],
    ));
    let row_id = state["rows"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(state["rows"][0]["state"], "released");
    assert_eq!(on_disk(&root, "R", &row_id).state, LifecycleState::Released);
    // Two commands in a row, the second without a revision: it is built from
    // the row the first left, as two edits of the browser are.
    let part = answer(headless(
        &mut app,
        "library_set_part",
        &[
            library.as_str(),
            "part=R-1",
            "manufacturer=Yageo",
            "mpn=RC0603-47K",
        ],
    ));
    assert_eq!(part["rows"][0]["manufacturer"], "Yageo");
    assert_eq!(part["rows"][0]["mpn"], "RC0603-47K");
    assert_eq!(part["rows"][0]["state"], "released");
    let stored = on_disk(&root, "R", &row_id);
    assert_eq!(stored.primary_mpn.manufacturer, "Yageo");
    assert_eq!(stored.primary_mpn.mpn, "RC0603-47K");
    assert_eq!(stored.state, LifecycleState::Released);
    // A side left out keeps its value.
    let only = answer(headless(
        &mut app,
        "library_set_part",
        &[library.as_str(), "part=R-1", "mpn=RC0603-1K"],
    ));
    assert_eq!(only["rows"][0]["manufacturer"], "Yageo");
    assert_eq!(only["rows"][0]["mpn"], "RC0603-1K");
}

#[test]
fn add_row_inserts_the_row_and_answers_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let library = named(id);
    let added = answer(headless(
        &mut app,
        "library_add_row",
        &[
            library.as_str(),
            "table=R",
            "part=R-2",
            "class=resistor",
            "description=47k 0603",
            "manufacturer=Yageo",
            "mpn=RC0603-47K",
        ],
    ));
    assert_eq!(added["count"], 1);
    let row = &added["rows"][0];
    assert_eq!(row["table"], "R");
    assert_eq!(row["internal_pn"], "R-2");
    assert_eq!(row["class"], "resistor");
    assert_eq!(row["description"], "47k 0603");
    assert_eq!(row["state"], "draft");
    assert!(
        row["revision"].is_u64(),
        "the revision the next edit checks"
    );
    let stored = on_disk(&root, "R", row["id"].as_str().unwrap());
    assert_eq!(stored.internal_pn.as_str(), "R-2");
    assert_eq!(stored.primary_mpn.mpn, "RC0603-47K");
    // The cache has it, so a query and a following edit find it.
    let (found, _) = queried(&mut app, &library, "R-2");
    assert_eq!(found, row["id"].as_str().unwrap());
    let edited = answer(headless(
        &mut app,
        "library_set_row",
        &[
            library.as_str(),
            "part=R-2",
            "field=description",
            "value=47k 1%",
        ],
    ));
    assert_eq!(edited["rows"][0]["description"], "47k 1%");
}

#[test]
fn add_row_refuses_an_unknown_table_and_a_taken_part_number() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let library = named(id);
    let reason = refusal(headless(
        &mut app,
        "library_add_row",
        &[library.as_str(), "table=Z", "part=Z-1"],
    ));
    assert!(reason.contains("has no table `Z`"), "{reason}");
    assert!(reason.contains("C, R"), "the tables are listed: {reason}");
    let reason = refusal(headless(
        &mut app,
        "library_add_row",
        &[library.as_str(), "table=C", "part=R-1"],
    ));
    assert!(
        reason.contains("already used by a row of table R"),
        "{reason}"
    );
    let adapter = LocalGitAdapter::open(&root).expect("opens");
    assert_eq!(adapter.read_table("R").expect("table").len(), 1);
    assert_eq!(adapter.read_table("C").expect("table").len(), 1);
}

#[test]
fn remove_row_deletes_the_row_and_answers_what_went() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let library = named(id);
    let (row_id, _) = queried(&mut app, &library, "C-1");
    let removed = answer(headless(
        &mut app,
        "library_remove_row",
        &[library.as_str(), "part=C-1"],
    ));
    assert_eq!(removed["count"], 0);
    assert_eq!(removed["rows"], serde_json::json!([]));
    assert_eq!(removed["removed"]["id"], row_id);
    assert_eq!(removed["removed"]["internal_pn"], "C-1");
    let adapter = LocalGitAdapter::open(&root).expect("opens");
    let id = RowId::from_uuid(Uuid::parse_str(&row_id).unwrap());
    assert!(
        adapter.read_row("C", id).is_err(),
        "the row is gone on disk"
    );
    let reason = refusal(headless(
        &mut app,
        "query_library",
        &[library.as_str(), "part=C-1"],
    ));
    assert!(reason.contains("has no part `C-1`"), "{reason}");
}

#[test]
fn a_part_the_library_has_not_is_refused_by_every_command_that_names_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _root, id) = mounted(&dir, false);
    let library = named(id);
    for (command, rest) in [
        ("library_set_row", vec!["field=description", "value=x"]),
        ("library_set_state", vec!["state=released"]),
        ("library_set_part", vec!["mpn=X"]),
        ("library_remove_row", vec![]),
    ] {
        let mut operands = vec![library.as_str(), "part=X-9"];
        operands.extend(rest);
        let reason = refusal(headless(&mut app, command, &operands));
        assert!(reason.contains("has no part `X-9`"), "{command}: {reason}");
    }
    let other = format!("library={}", Uuid::now_v7());
    let reason = refusal(headless(
        &mut app,
        "library_set_state",
        &[other.as_str(), "part=R-1", "state=released"],
    ));
    assert!(reason.contains("is not open"), "{reason}");
}

#[test]
fn a_read_only_library_is_refused_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, true);
    let library = named(id);
    let (row_id, _) = queried(&mut app, &library, "R-1");
    let before = std::fs::read(&root).expect("the library file");
    for (command, rest) in [
        ("library_add_row", vec!["table=R", "part=R-2"]),
        (
            "library_set_row",
            vec!["part=R-1", "field=description", "value=x"],
        ),
        ("library_set_state", vec!["part=R-1", "state=released"]),
        ("library_set_part", vec!["part=R-1", "mpn=X"]),
        ("library_remove_row", vec!["part=R-1"]),
    ] {
        let mut operands = vec![library.as_str()];
        operands.extend(rest);
        let reason = refusal(headless(&mut app, command, &operands));
        assert!(reason.contains("is read-only"), "{command}: {reason}");
    }
    assert_eq!(std::fs::read(&root).expect("the file"), before);
    assert_eq!(on_disk(&root, "R", &row_id).description, "");
}

/// An open row has no file of its own: the list says what the save of its
/// editor meets.
#[test]
fn an_open_row_says_its_save_is_refused_only_in_a_read_only_library() {
    use crate::library::messages::EditorMsg;
    use crate::library::state::{ComponentPreviewState, EditorAddress};
    for (is_read_only, cause) in [
        (false, Value::Null),
        (true, Value::from("library_read_only")),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, id) = mounted(&dir, is_read_only);
        let (row_id, _) = queried(&mut app, &named(id), "R-1");
        let row = on_disk(&root, "R", &row_id);
        let row_id = RowId::from_uuid(row.row_id);
        let address = EditorAddress::new(root.clone(), "R".into(), row_id);
        app.open_row_editor(address, ComponentPreviewState::from_row(row));

        let list = answer(headless(&mut app, "list_documents", &["kind=component"]));
        let said = &list["documents"][0]["save_refused"];
        assert_eq!(said["cause"], cause, "{list}");

        let _ = app.update(Message::Library(LibraryMessage::EditorEvent {
            library_path: root,
            table: "R".into(),
            row_id,
            msg: EditorMsg::SaveDraft,
        }));
        let is_refused = app.document_view.error_notice.is_some();
        assert_eq!(is_refused, is_read_only, "the save");
    }
}

#[test]
fn a_table_being_renamed_is_refused_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let open = app.update(Message::Library(LibraryMessage::OpenLibraryBrowser(
        root.clone(),
    )));
    settle(&mut app, open);
    {
        let browser = app
            .library
            .library_browsers
            .get_mut(&root)
            .expect("the browser is open");
        browser.renaming_table = Some(("R".into(), "Q".into()));
        browser.rename_saving = true;
    }
    let library = named(id);
    let (row_id, _) = queried(&mut app, &library, "R-1");
    for (command, rest) in [
        ("library_add_row", vec!["table=R", "part=R-2"]),
        (
            "library_set_row",
            vec!["part=R-1", "field=description", "value=x"],
        ),
        ("library_remove_row", vec!["part=R-1"]),
    ] {
        let mut operands = vec![library.as_str()];
        operands.extend(rest);
        let reason = refusal(headless(&mut app, command, &operands));
        assert!(reason.contains("is being renamed"), "{command}: {reason}");
    }
    assert_eq!(on_disk(&root, "R", &row_id).description, "");
    // A row of the other table is not held up.
    let done = answer(headless(
        &mut app,
        "library_set_state",
        &[library.as_str(), "part=C-1", "state=in_review"],
    ));
    assert_eq!(done["rows"][0]["state"], "in_review");
}

#[test]
fn a_stale_revision_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let library = named(id);
    let (row_id, read) = queried(&mut app, &library, "R-1");
    // Another edit moves the row on after the revision was read.
    answer(headless(
        &mut app,
        "library_set_row",
        &[
            library.as_str(),
            "part=R-1",
            "field=description",
            "value=first",
        ],
    ));
    let stale = format!("revision={read}");
    let reason = refusal(headless(
        &mut app,
        "library_set_row",
        &[
            library.as_str(),
            "part=R-1",
            "field=description",
            "value=second",
            stale.as_str(),
        ],
    ));
    assert!(reason.contains("changed after it was read"), "{reason}");
    assert_eq!(on_disk(&root, "R", &row_id).description, "first");
    // The revision the row has now is the base of an edit that lands.
    let (_, current) = queried(&mut app, &library, "R-1");
    let fresh = format!("revision={current}");
    let done = answer(headless(
        &mut app,
        "library_set_row",
        &[
            library.as_str(),
            "part=R-1",
            "field=description",
            "value=second",
            fresh.as_str(),
        ],
    ));
    assert_eq!(done["rows"][0]["description"], "second");
    assert_eq!(on_disk(&root, "R", &row_id).description, "second");
    // A stale delete is refused the same way and the row stays.
    let reason = refusal(headless(
        &mut app,
        "library_remove_row",
        &[library.as_str(), "part=R-1", stale.as_str()],
    ));
    assert!(reason.contains("changed after it was read"), "{reason}");
    assert_eq!(on_disk(&root, "R", &row_id).description, "second");
}

#[test]
fn an_invalid_field_state_revision_or_value_is_refused_with_why() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let library = named(id);
    let (row_id, _) = queried(&mut app, &library, "R-1");
    let cases: [(&str, Vec<&str>, &str); 7] = [
        (
            "library_set_row",
            vec!["field=colour", "value=red"],
            "has no field `colour`",
        ),
        (
            "library_set_row",
            vec!["field=internal_pn", "value= "],
            "cannot be empty",
        ),
        (
            "library_set_row",
            vec!["field=internal_pn", "value=C-1"],
            "already used by a row of table C",
        ),
        (
            "library_set_row",
            vec!["field=parameters.", "value=x"],
            "has no field",
        ),
        (
            "library_set_state",
            vec!["state=shipped"],
            "must be draft, in_review, released, deprecated or obsolete",
        ),
        (
            "library_set_state",
            vec!["state=released", "revision=latest"],
            "must be a whole number",
        ),
        (
            "library_set_part",
            vec![],
            "needs `manufacturer`, `mpn` or both",
        ),
    ];
    for (command, rest, expected) in cases {
        let mut operands = vec![library.as_str(), "part=R-1"];
        operands.extend(rest);
        let reason = refusal(headless(&mut app, command, &operands));
        assert!(reason.contains(expected), "{command}: {reason}");
    }
    let stored = on_disk(&root, "R", &row_id);
    assert_eq!(stored.internal_pn.as_str(), "R-1");
    assert_eq!(stored.state, LifecycleState::Draft);
}

#[test]
fn the_window_path_answers_as_a_headless_run_does() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let library = named(id);
    let command = AppCommandId::new("library_set_state").expect("a catalog id");
    let operands = [library.as_str(), "part=C-1", "state=deprecated"];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, task) = app.run_operands_settled(&command, &args);
    settle(&mut app, task);
    let done = answer(outcome);
    assert_eq!(done["rows"][0]["state"], "deprecated");
    let stored = on_disk(&root, "C", done["rows"][0]["id"].as_str().unwrap());
    assert_eq!(stored.state, LifecycleState::Deprecated);
}

/// The CLI confines the file a library write lands in like any write
/// target, so it asks the app which file the `library` operand names.
#[test]
fn the_runner_can_ask_which_file_a_library_write_lands_in() {
    let dir = tempfile::tempdir().unwrap();
    let (app, root, id) = mounted(&dir, false);
    assert_eq!(
        app.library_path(&id.to_string()).expect("named by id"),
        root
    );
    let by_path = root.display().to_string();
    assert_eq!(app.library_path(&by_path).expect("named by path"), root);
    let reason = app
        .library_path(&Uuid::now_v7().to_string())
        .expect_err("not open");
    assert!(reason.contains("is not open"), "{reason}");
}

/// A primitive listing entry of `kind` named `name`.
fn listed(name: &str, kind: signex_library::PrimitiveKind) -> signex_library::PrimitiveSummary {
    signex_library::PrimitiveSummary {
        uuid: Uuid::now_v7(),
        name: name.into(),
        kind,
        used_by_count: 0,
        file: None,
    }
}

/// Lists `symbols` and `footprints` in the library `id`, as its primitive
/// files would after a read. Done before each command, since a write's
/// re-read lists what is on disk.
fn list_primitives(
    app: &mut Signex,
    id: Uuid,
    symbols: &[signex_library::PrimitiveSummary],
    footprints: &[signex_library::PrimitiveSummary],
) {
    let open = app
        .library
        .open_libraries
        .iter_mut()
        .find(|library| library.library_id == id)
        .expect("mounted");
    open.cached_symbols = symbols.to_vec();
    open.cached_footprints = footprints.to_vec();
}

/// #4044: `library_add_row` links a symbol and a footprint of the library
/// by name or id; `library_set_row` changes one link and leaves the other
/// and every other cell alone; an unknown or ambiguous name is refused,
/// naming what the library has, and writes nothing.
#[test]
fn add_and_set_row_link_a_symbol_and_a_footprint_by_name_or_id() {
    use signex_library::PrimitiveKind::{Footprint, Symbol};

    let dir = tempfile::tempdir().unwrap();
    let (mut app, root, id) = mounted(&dir, false);
    let library = named(id);
    let symbols = [
        listed("Resistor", Symbol),
        listed("Capacitor", Symbol),
        listed("Twin", Symbol),
        listed("Twin", Symbol),
    ];
    let footprints = [listed("R0603", Footprint), listed("C0603", Footprint)];
    let (resistor, capacitor) = (symbols[0].uuid, symbols[1].uuid);
    let (r0603, c0603) = (footprints[0].uuid, footprints[1].uuid);

    list_primitives(&mut app, id, &symbols, &footprints);
    let by_id = format!("footprint={r0603}");
    let added = answer(headless(
        &mut app,
        "library_add_row",
        &[
            library.as_str(),
            "table=R",
            "part=R-2",
            "description=47k",
            "symbol=Resistor",
            &by_id,
        ],
    ));
    let row = &added["rows"][0];
    assert_eq!(row["symbol"]["id"], resistor.to_string());
    assert_eq!(row["symbol"]["library"], id.to_string());
    assert_eq!(row["footprint"]["id"], r0603.to_string());
    let row_id = row["id"].as_str().unwrap().to_string();
    let stored = on_disk(&root, "R", &row_id);
    assert_eq!(stored.symbol_ref, PrimitiveRef::new(id, resistor));
    assert_eq!(stored.footprint_ref, Some(PrimitiveRef::new(id, r0603)));

    list_primitives(&mut app, id, &symbols, &footprints);
    answer(headless(
        &mut app,
        "library_set_row",
        &[library.as_str(), "part=R-2", "symbol=Capacitor"],
    ));
    let stored = on_disk(&root, "R", &row_id);
    assert_eq!(stored.symbol_ref, PrimitiveRef::new(id, capacitor));
    assert_eq!(stored.footprint_ref, Some(PrimitiveRef::new(id, r0603)));
    assert_eq!(stored.description, "47k");

    list_primitives(&mut app, id, &symbols, &footprints);
    answer(headless(
        &mut app,
        "library_set_row",
        &[
            library.as_str(),
            "part=R-2",
            "footprint=C0603",
            "field=description",
            "value=47k 1%",
        ],
    ));
    let before = on_disk(&root, "R", &row_id);
    assert_eq!(before.symbol_ref, PrimitiveRef::new(id, capacitor));
    assert_eq!(before.footprint_ref, Some(PrimitiveRef::new(id, c0603)));
    assert_eq!(before.description, "47k 1%");
    assert_eq!(before.internal_pn.as_str(), "R-2");

    let cases: [(&str, Vec<&str>, &str); 5] = [
        (
            "library_add_row",
            vec!["table=R", "part=R-3", "symbol=Nope"],
            "has no symbol `Nope`: its symbols are Capacitor, Resistor, Twin, Twin",
        ),
        (
            "library_set_row",
            vec!["part=R-2", "symbol=Twin"],
            "symbol name `Twin` matches 2 symbols of library parts",
        ),
        (
            "library_set_row",
            vec![
                "part=R-2",
                "footprint=R0805",
                "field=description",
                "value=x",
            ],
            "has no footprint `R0805`: its footprints are C0603, R0603",
        ),
        (
            "library_set_row",
            vec!["part=R-2"],
            "needs the operand `field`",
        ),
        // A `value` is not dropped silently when `field` is missing.
        (
            "library_set_row",
            vec!["part=R-2", "symbol=Resistor", "value=x"],
            "needs the operand `field`",
        ),
    ];
    for (command, rest, expected) in cases {
        list_primitives(&mut app, id, &symbols, &footprints);
        let mut operands = vec![library.as_str()];
        operands.extend(rest);
        let reason = refusal(headless(&mut app, command, &operands));
        assert!(reason.contains(expected), "{command}: {reason}");
    }
    let adapter = LocalGitAdapter::open(&root).expect("opens");
    assert_eq!(adapter.read_table("R").expect("table").len(), 2, "no R-3");
    let after = on_disk(&root, "R", &row_id);
    assert_eq!(after.symbol_ref, before.symbol_ref);
    assert_eq!(after.footprint_ref, before.footprint_ref);
    assert_eq!(after.description, before.description);
}

/// #4044 end to end: a row `library_add_row` adds with a real symbol and a
/// real footprint of the library is placed by `place_component`, and the
/// placed part carries that footprint, which is what the board reads (#1842).
#[test]
fn a_row_added_with_its_links_is_placed_with_its_footprint() {
    use super::part_operand_tests::{app as app_with, library as library_with_symbol};
    use crate::app::handlers::canvas::placement_tests::grid;
    use signex_library::PrimitiveKind::{Footprint as FootprintKind, Symbol as SymbolKind};
    use signex_library::primitive::Footprint;

    const FOOTPRINT: &str = "SOIC-8";
    let lib = library_with_symbol();
    let footprint = Footprint::empty(FOOTPRINT);
    let footprint_id = footprint.uuid;
    LocalGitAdapter::open(&lib.snxlib)
        .expect("opens")
        .save_footprint(footprint, "seed footprint")
        .expect("save footprint");
    let mut app = app_with(&lib);
    let summary = |uuid: Uuid, name: &str, kind| signex_library::PrimitiveSummary {
        uuid,
        name: name.into(),
        kind,
        used_by_count: 0,
        file: None,
    };
    list_primitives(
        &mut app,
        lib.id,
        &[summary(lib.symbol.uuid, "TWO", SymbolKind)],
        &[summary(footprint_id, FOOTPRINT, FootprintKind)],
    );

    let library = named(lib.id);
    let symbol = format!("symbol={}", lib.symbol.uuid);
    let added = answer(headless(
        &mut app,
        "library_add_row",
        &[
            library.as_str(),
            "table=ICs",
            "part=SNX-LINKED",
            &symbol,
            "footprint=SOIC-8",
        ],
    ));
    assert_eq!(
        added["rows"][0]["footprint"]["id"],
        footprint_id.to_string()
    );

    let at = grid(8.0, 16.0);
    let command = AppCommandId::new("place_component").expect("a catalog id");
    let place_at = format!("at={},{}", at.x, at.y);
    let operands = [library.as_str(), "part=SNX-LINKED", place_at.as_str()];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, task) = app.run_operands_settled(&command, &args);
    settle(&mut app, task);
    answer(outcome);
    let placed = &app
        .document_state
        .active_engine()
        .expect("engine")
        .document()
        .symbols;
    assert_eq!(placed.len(), 1, "one part placed");
    assert_eq!(placed[0].footprint, FOOTPRINT);
}
