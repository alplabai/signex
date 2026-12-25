//! #4056: in a headless run, `read_document` of a project sheet that is not
//! loaded keeps it loaded tabless for the rest of the run, so the revision it
//! answers is one a following edit's `expect_revision` matches without
//! `open_document`. A stale revision is still refused, a read writes
//! nothing, and a save after the file changed on disk does not overwrite it.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::HeaderRead;
use super::headers::read_header_id;
use super::tests::app_with_project;
use crate::app::command::queries::tests::{SHEET, sheet};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// The project of `app_with_project`, its two sheets on disk with their heads
/// read and none loaded, in an app configured as a headless run.
fn headless_project(dir: &Path) -> Signex {
    for (name, id) in [("Top", SHEET), ("Sub", SHEET + 1)] {
        let file = dir.join(format!("{name}.snxsch"));
        signex_engine::Engine::new_with_path(sheet(id), Some(file))
            .expect("engine")
            .save()
            .expect("sheet on disk");
    }
    let mut app = app_with_project(dir);
    crate::test_adapter::saves_to_disk(&mut app);
    let project = app.document_state.projects[0].id;
    let reads = ["Top.snxsch", "Sub.snxsch"]
        .map(|name| HeaderRead {
            modified: None,
            path: dir.join(name),
            id: read_header_id(&dir.join(name)),
        })
        .to_vec();
    let _ = app.handle_document_headers_read(project, reads);
    app.configure_headless(Default::default());
    app
}

/// Run `name` with `operands` as a headless run does.
fn run(app: &mut Signex, name: &str, operands: &[String]) -> (CommandOutcome, iced::Task<Message>) {
    let command = AppCommandId::new(name).expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_headless_command_in_test(&command, args)
}

/// [`run`], its task driven to its end.
fn run_settled(app: &mut Signex, name: &str, operands: &[String]) -> CommandOutcome {
    let (outcome, task) = run(app, name, operands);
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("settled");
    outcome
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn document(path: &Path) -> String {
    format!("document={}", path.display())
}

/// The revision `read_document` of `sheet` answers.
fn read_revision(app: &mut Signex, sheet: &Path) -> u64 {
    let read = answered(run_settled(app, "read_document", &[document(sheet)]));
    assert_eq!(read["document"]["loaded"], true, "{read}");
    read["revision"].as_u64().expect("a revision")
}

/// `apply_edits` placing one junction on `sheet`, checked at `revision`, at
/// a point of the sheet's 1.27 mm grid, where a click lands (#3841).
fn place_junction(app: &mut Signex, sheet: &Path, revision: u64) -> CommandOutcome {
    let edits = json!([{"id": "place_junction", "args": {"at": [50.8, 50.8]}}]);
    run_settled(
        app,
        "apply_edits",
        &[
            document(sheet),
            format!("expect_revision={revision}"),
            format!("edits={edits}"),
        ],
    )
}

fn sub(dir: &Path) -> PathBuf {
    dir.join("Sub.snxsch")
}

#[test]
fn a_read_sheet_takes_an_edit_at_the_revision_the_read_answered() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = headless_project(dir.path());
    let sub = sub(dir.path());

    let revision = read_revision(&mut app, &sub);
    let applied = place_junction(&mut app, &sub, revision);

    assert!(
        matches!(applied, CommandOutcome::Answered(_)),
        "{applied:?}"
    );
    let engine = &app.document_state.engines[&sub];
    assert!(engine.revision() > revision, "the edit ran");
    assert!(app.document_state.is_document_dirty(&sub));
    assert!(app.document_state.tabs.is_empty(), "no tab was opened");
}

#[test]
fn a_stale_revision_from_the_read_is_still_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = headless_project(dir.path());
    let sub = sub(dir.path());
    let revision = read_revision(&mut app, &sub);
    let first = place_junction(&mut app, &sub, revision);
    assert!(matches!(first, CommandOutcome::Answered(_)), "{first:?}");
    let now = app.document_state.engines[&sub].revision();

    let stale = place_junction(&mut app, &sub, revision);

    assert!(
        matches!(stale, CommandOutcome::Disabled { .. }),
        "{stale:?}"
    );
    assert_eq!(
        app.document_state.engines[&sub].revision(),
        now,
        "nothing ran"
    );
}

#[test]
fn a_read_only_run_leaves_the_file_as_it_was() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = headless_project(dir.path());
    let sub = sub(dir.path());
    let before = std::fs::read(&sub).expect("sheet bytes");

    read_revision(&mut app, &sub);
    read_revision(&mut app, &sub);

    assert!(app.document_state.engines.contains_key(&sub), "kept");
    assert!(!app.document_state.is_document_dirty(&sub));
    assert!(app.document_state.tabs.is_empty(), "no tab was opened");
    assert_eq!(std::fs::read(&sub).expect("sheet bytes"), before);
    let listed = answered(run_settled(&mut app, "list_documents", &[]));
    let entry = (listed["documents"].as_array().expect("documents").iter())
        .find(|entry| entry["path"] == sub.display().to_string())
        .cloned()
        .expect("listed");
    assert_eq!(
        (entry["loaded"].clone(), entry["dirty"].clone()),
        (json!(true), json!(false)),
        "{entry}"
    );
}

/// The control for the test below: with the disk unchanged, the save of the
/// edit writes the file and leaves the sheet clean.
#[test]
fn a_save_of_an_edit_on_a_read_sheet_writes_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = headless_project(dir.path());
    let sub = sub(dir.path());
    let before = std::fs::read(&sub).expect("sheet bytes");
    let revision = read_revision(&mut app, &sub);
    let applied = place_junction(&mut app, &sub, revision);
    assert!(
        matches!(applied, CommandOutcome::Answered(_)),
        "{applied:?}"
    );

    run_settled(&mut app, "save_document", &[document(&sub)]);

    assert_ne!(std::fs::read(&sub).expect("sheet bytes"), before, "written");
    assert!(!app.document_state.is_document_dirty(&sub), "saved");
}

#[test]
fn a_save_after_the_file_changed_on_disk_does_not_overwrite_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = headless_project(dir.path());
    let sub = sub(dir.path());
    let revision = read_revision(&mut app, &sub);
    let mut theirs = sheet(SHEET + 1);
    theirs.paper_size = "A3".into();
    signex_engine::Engine::new_with_path(theirs, Some(sub.clone()))
        .expect("engine")
        .save()
        .expect("their change on disk");
    let changed = std::fs::read(&sub).expect("sheet bytes");
    let applied = place_junction(&mut app, &sub, revision);
    assert!(
        matches!(applied, CommandOutcome::Answered(_)),
        "{applied:?}"
    );

    run_settled(&mut app, "save_document", &[document(&sub)]);

    assert_eq!(
        std::fs::read(&sub).expect("sheet bytes"),
        changed,
        "their change on disk is kept"
    );
    assert!(
        app.document_state.is_document_dirty(&sub),
        "the edit stays unsaved"
    );
}
