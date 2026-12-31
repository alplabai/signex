//! A command names a diagram that is not open (#2796): the headless route
//! reads it first and runs the command when the read lands, as `open_document`
//! would have; the diagram is held without a tab. A file that does not read,
//! or a diagram outside every open project, is refused with why.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::{RenderTranslatable, Translatable, ids};
use signex_types::block_diagram::read_block_diagram;

use super::BlockDiagramMsg;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::OperandValues;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::DocumentState;
use crate::app::state::command_registry::CommandRegistryBuilder;
use crate::app::state::queries::{CoreQuery, QueryAnswer, QueryRefusal};
use crate::app::{Message, Signex};
use crate::command::catalog::built_in_catalog;
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

const DCDC: &str =
    include_str!("../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

fn app_in(dir: &tempfile::TempDir) -> Signex {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    crate::test_adapter::saves_to_disk(&mut app);
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    app
}

fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    TaskDriver::new().settle(app, task).expect("settles");
    outcome
}

fn answer(app: &mut Signex, id: &str, operands: &[&str]) -> Value {
    match run(app, id, operands) {
        CommandOutcome::Answered(value) => value,
        other => panic!("{id} did not answer: {other:?}"),
    }
}

fn document(path: &Path) -> String {
    format!("document={}", path.display())
}

/// The corpus diagram saved in the project folder, not open.
fn on_disk(dir: &tempfile::TempDir) -> PathBuf {
    let path = dir.path().join("dcdc-buck.snxblk");
    std::fs::write(&path, DCDC).expect("write the diagram");
    path
}

#[test]
fn an_edit_on_a_diagram_not_open_reads_it_first_and_holds_it_without_a_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(&dir);
    let path = on_disk(&dir);
    let tabs = app.document_state.tabs.len();

    let added = answer(&mut app, "block_add", &[&document(&path), "name=Sensor"]);
    let id = added["id"]
        .as_str()
        .expect("the new block's id")
        .to_string();
    let editor = app.open_diagram(&path).expect("open");
    assert!(
        editor
            .doc
            .diagram
            .blocks
            .iter()
            .any(|b| b.id.to_string() == id)
    );
    assert!(editor.doc.is_dirty(), "unsaved until saved");
    assert_eq!(app.document_state.tabs.len(), tabs, "no tab was opened");
    assert_eq!(
        std::fs::read_to_string(&path).expect("kept"),
        DCDC,
        "nothing written"
    );

    // The next command finds it open; save writes it.
    let queried = answer(&mut app, "query_block_diagram", &[&document(&path)]);
    assert_eq!(queried["dirty"], true, "{queried}");
    let saved = run(&mut app, "save_document", &[&document(&path)]);
    assert!(matches!(saved, CommandOutcome::Ran), "{saved:?}");
    let read = read_block_diagram(&path).expect("reads").diagram;
    assert!(read.blocks.iter().any(|b| b.id.to_string() == id));
}

/// `block_remove`, planned by the core, waits for the read as the others do.
#[test]
fn a_block_of_a_diagram_not_open_is_removed_once_it_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(&dir);
    let path = on_disk(&dir);
    let blocks = read_block_diagram(&path).expect("reads").diagram.blocks;
    let first = blocks[0].id;

    let id = format!("id={first}");
    let _ = answer(&mut app, "block_remove", &[&document(&path), &id]);

    let left = &app.open_diagram(&path).expect("open").doc.diagram.blocks;
    assert_eq!(left.len(), blocks.len() - 1);
    assert!(left.iter().all(|block| block.id != first));
}

/// #3792: a command run again after its read that waits once more answers
/// its caller with the outcome of that second wait, not `Deferred`. Here the
/// command, run again, names a second diagram that is not open either, so it
/// reads that one and waits for it.
#[test]
fn a_command_that_waits_again_after_its_read_answers_with_the_final_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(&dir);
    let first = on_disk(&dir);
    let second = dir.path().join("second.snxblk");
    let empty = include_str!("../../../../signex-types/tests/corpus/block_diagram/empty.snxblk");
    std::fs::write(&second, empty).expect("write the second diagram");
    let command = AppCommandId::new("block_add").expect("a catalog id");
    let operands = |path: &Path| {
        CommandArgs::parse_operands(&command, &[&document(path), "name=Sensor"])
            .expect("operands parse")
    };

    let (outcome, task) = app.run_operands(&command, &operands(&first));
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("not deferred: {outcome:?}");
    };
    let landed = TaskDriver::new().outputs(task).expect("the read lands");
    let mut next = Vec::new();
    for message in landed {
        let message = match message {
            Message::BlockDiagram(BlockDiagramMsg::ReadForCommand {
                path,
                result,
                mut rerun,
            }) => {
                rerun.waiting.args = operands(&second);
                Message::BlockDiagram(BlockDiagramMsg::ReadForCommand {
                    path,
                    result,
                    rerun,
                })
            }
            message => message,
        };
        next.push(app.update(message));
    }
    let (outcome, _) = app.settle_deferred(ticket, iced::Task::batch(next));

    let CommandOutcome::Answered(added) = outcome else {
        panic!("not the final outcome: {outcome:?}");
    };
    let id = added["id"].as_str().expect("the new block's id");
    let editor = app
        .open_diagram(&second)
        .expect("the second diagram is held");
    assert!(
        editor
            .doc
            .diagram
            .blocks
            .iter()
            .any(|b| b.id.to_string() == id)
    );
}

#[test]
fn a_query_on_a_diagram_not_open_reads_it_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(&dir);
    let path = on_disk(&dir);
    let queried = answer(&mut app, "query_block_diagram", &[&document(&path)]);
    assert_eq!(queried["dirty"], false, "{queried}");
    assert_eq!(
        queried["diagram"]["blocks"].as_array().map(Vec::len),
        Some(6)
    );
}

/// Answers how many diagrams are open; with none, it asks for the read.
fn counts_open_diagrams(
    docs: &DocumentState,
    _: &CallContext<()>,
    _: &OperandValues,
) -> QueryAnswer {
    match docs.block_diagrams.editors.len() {
        0 => Err(QueryRefusal::DiagramNotOpen(Translatable::new(
            ids::NOTICE_EDIT_COMMAND_FAILED,
        ))),
        open => Ok(json!({ "open": open }).into()),
    }
}

/// The query asked again after the read is the one the app's registry holds,
/// also when it was registered only while the app was made.
#[test]
fn a_query_registered_only_at_construction_answers_after_the_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(&dir);
    let path = on_disk(&dir);
    app.commands = CommandRegistryBuilder::new(built_in_catalog())
        .queries([("document_info", CoreQuery::new(counts_open_diagrams))])
        .build()
        .expect("one id");

    let counted = answer(&mut app, "document_info", &[&document(&path)]);

    assert_eq!(counted, json!({ "open": 1 }));
}

#[test]
fn a_file_that_does_not_read_or_lies_outside_every_project_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(&dir);
    let broken = dir.path().join("broken.snxblk");
    std::fs::write(&broken, "not a diagram").expect("write");
    let outcome = run(&mut app, "block_add", &[&document(&broken), "name=A"]);
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(
        reason
            .render_en_us()
            .contains("could not be read as a block diagram"),
        "{}",
        reason.render_en_us()
    );
    assert!(app.document_state.block_diagrams.editors.is_empty());

    let elsewhere = tempfile::tempdir().unwrap();
    let outside = on_disk(&elsewhere);
    let outcome = run(&mut app, "block_add", &[&document(&outside), "name=A"]);
    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    assert!(app.document_state.block_diagrams.editors.is_empty());
}

/// #3491: a command's answer for a diagram that did not read carries the
/// catalog's reason. Said through the answer's builder: a read fails only in
/// the file system's or the format's words (the test above), so the catalog
/// reasons reach this path only that way.
#[test]
fn a_command_on_a_diagram_that_did_not_read_says_the_catalog_reason() {
    let path = crate::diagnostics::long_test_dir().join("Superseded.snxblk");
    let i18n = signex_i18n::I18n::en_us();

    let reason = super::on_demand::unread(&path, &super::FileFailure::Superseded, &i18n);

    assert_eq!(
        reason.render_en_us().replace(['\u{2068}', '\u{2069}'], ""),
        "Superseded.snxblk could not be read as a block diagram: \
         a newer save of the file was written"
    );
}

#[test]
fn export_names_a_diagram_that_is_not_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(&dir);
    crate::app::handlers::menu::export::tests::bind_projects(&mut app);
    let path = on_disk(&dir);
    let svg = dir.path().join("blocks.svg");
    let target = format!("path={}", svg.display());
    let exported = answer(
        &mut app,
        "export_block_diagram",
        &[&document(&path), &target],
    );
    assert_eq!(exported["blocks"], 6, "{exported}");
    assert!(svg.exists());
    assert!(
        app.document_state.block_diagrams.editors.is_empty(),
        "the export reads the saved file and opens nothing"
    );
}

#[test]
fn a_person_opening_the_file_later_sees_the_held_edits() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(&dir);
    let path = on_disk(&dir);
    let added = answer(&mut app, "block_add", &[&document(&path), "name=Later"]);
    let id = added["id"].as_str().expect("id").to_string();
    let task = app.open_block_diagram_file(path.clone());
    TaskDriver::new().settle(&mut app, task).expect("settles");
    assert!(app.block_diagram_tab(&path).is_some());
    let editor = app.open_diagram(&path).expect("open");
    assert!(
        editor
            .doc
            .diagram
            .blocks
            .iter()
            .any(|b| b.id.to_string() == id)
    );
}
