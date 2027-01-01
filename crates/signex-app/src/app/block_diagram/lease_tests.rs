//! #3174: a block diagram (`.snxblk`) asks the document lease hook (#3076)
//! before every edit, undo and redo, from its tab, from the `block_*`
//! commands and from a generate or regenerate that writes it; a held diagram
//! changes nothing and its file stays as it is. Its undo steps carry who made
//! them (#3067), so `query_provenance` lists them.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use signex_engine::{StepOrigin, StepProvenance};
use signex_i18n::RenderTranslatable;
use signex_types::block_diagram::BlockDiagram;
use signex_types::schematic::Point;
use uuid::Uuid;

use super::state::DiagramItem;
use super::{BlockDiagramMsg, TabEvent};
use crate::app::block_diagram_sync::tests::{app_on, write_hierarchy};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{HELD_REASON, LeaseBook, hold, holder_host, release};
use crate::app::{Message, Signex};
use crate::extension::EditKind;
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;
use crate::test_scope::OwnLines;

/// The diagrams' names: each test its own, so the Messages lines one test
/// counts are its own.
const TAB_NAME: &str = "LeaseHeldTab";
const COMMAND_NAME: &str = "LeaseHeldCommands";
const PROVENANCE_NAME: &str = "ProvenanceDiagram";

pub(super) fn send(app: &mut Signex, path: &Path, event: TabEvent) -> iced::Task<Message> {
    app.update(Message::from(BlockDiagramMsg::Tab {
        path: path.to_path_buf(),
        event,
    }))
}

pub(super) fn diagram(app: &Signex, path: &Path) -> BlockDiagram {
    app.document_state.block_diagrams.editors[path]
        .diagram
        .clone()
}

/// How many undo and redo steps the diagram holds.
pub(super) fn stacks(app: &Signex, path: &Path) -> (usize, usize) {
    let editor = &app.document_state.block_diagrams.editors[path];
    (editor.undo.len(), editor.redo.len())
}

/// Run `id` with `operands` as a headless run does, its tasks driven.
pub(super) fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    TaskDriver::new().settle(app, task).expect("settles");
    outcome
}

/// The reason a refused command gives, in en-US.
fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The kinds the hook was asked about `path`, in order.
pub(super) fn asked(book: &Arc<Mutex<LeaseBook>>, path: &Path) -> Vec<EditKind> {
    let book = book.lock().expect("the book");
    (book.asked.iter())
        .filter(|(asked, _)| asked == path)
        .map(|(_, kind)| *kind)
        .collect()
}

pub(super) fn forget_asked(book: &Arc<Mutex<LeaseBook>>) {
    book.lock().expect("the book").asked.clear();
}

/// The Messages lines that name the diagram `name`'s file and the hold.
fn held_lines(caught: &OwnLines, name: &str) -> usize {
    let file = format!("{name}.snxblk");
    caught
        .messages()
        .iter()
        .filter(|message| message.contains(&file) && message.contains(HELD_REASON))
        .count()
}

/// The project of `dir` (root `top.snxsch` with one child) with the holder
/// installed, holding nothing yet, and the diagram `name` open: two blocks
/// added, the second undone (one undo and one redo step), and saved.
pub(super) fn diagram_setup(dir: &Path, name: &str) -> (Signex, PathBuf, Arc<Mutex<LeaseBook>>) {
    write_hierarchy(dir, &[("Alpha", "a.snxsch")]);
    let (host, book) = holder_host();
    let mut app = app_on(dir).with_extensions(host);
    let project = app.document_state.projects[0].id;
    let path = app
        .new_block_diagram_in(project, Some(name))
        .expect("a new diagram");
    let _ = send(&mut app, &path, TabEvent::AddBlockPressed);
    let _ = send(&mut app, &path, TabEvent::AddBlockPressed);
    let _ = send(&mut app, &path, TabEvent::UndoPressed);
    let task = send(&mut app, &path, TabEvent::SavePressed);
    TaskDriver::new().settle(&mut app, task).expect("saves");
    assert!(path.exists(), "the diagram is on disk");
    assert_eq!(stacks(&app, &path), (1, 1));
    (app, path, book)
}

#[test]
fn a_held_diagram_refuses_every_tab_edit_undo_and_redo_with_one_line() {
    // Every tab event is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, path, book) = diagram_setup(dir.path(), TAB_NAME);
    let block = diagram(&app, &path).blocks[0].id;
    hold(&book, &path);
    forget_asked(&book);
    let bytes = std::fs::read(&path).expect("the file");
    let before = diagram(&app, &path);

    let events = [
        TabEvent::AddBlockPressed,
        TabEvent::BlockMoved {
            block,
            to: Point::new(123.0, 77.0),
        },
        TabEvent::ItemPicked {
            item: Some(DiagramItem::Block(block)),
            add: false,
        },
        TabEvent::AddPortPressed,
        TabEvent::GroupPressed,
        TabEvent::DeletePressed,
        TabEvent::UndoPressed,
        TabEvent::RedoPressed,
    ];
    for event in events {
        let _ = send(&mut app, &path, event.clone());
        assert_eq!(diagram(&app, &path), before, "{event:?} changed it");
        assert_eq!(stacks(&app, &path), (1, 1), "{event:?} moved a step");
    }
    use EditKind::{Edit, Redo, Undo};
    assert_eq!(
        asked(&book, &path),
        [Edit, Edit, Edit, Edit, Edit, Undo, Redo],
        "every edit, the undo and the redo were asked; a pick was not"
    );
    assert_eq!(
        held_lines(&caught, TAB_NAME),
        1,
        "one Messages line for the document"
    );
    assert!(!app.document_state.is_document_dirty(&path));
    assert_eq!(std::fs::read(&path).expect("the file"), bytes);

    // The tab's Re-sync would merge into the diagram: not run either.
    let _ = send(&mut app, &path, TabEvent::ResyncPressed);
    assert_eq!(asked(&book, &path).last(), Some(&Edit));
    assert_eq!(diagram(&app, &path), before);

    release(&book);
    let _ = send(&mut app, &path, TabEvent::AddBlockPressed);
    assert_eq!(diagram(&app, &path).blocks.len(), before.blocks.len() + 1);
}

#[test]
fn a_held_diagram_refuses_the_block_commands_and_their_undo_and_redo() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, path, book) = diagram_setup(dir.path(), COMMAND_NAME);
    let block = diagram(&app, &path).blocks[0].id;
    hold(&book, &path);
    forget_asked(&book);
    let before = diagram(&app, &path);
    let doc = format!("document={}", path.display());
    let id = format!("id={block}");
    let (doc, id) = (doc.as_str(), id.as_str());
    let commands: [(&str, Vec<&str>); 5] = [
        ("block_add", vec![doc, "name=Held"]),
        ("block_set", vec![doc, id, "name=Renamed"]),
        ("block_remove", vec![doc, id]),
        ("undo", vec![doc]),
        ("redo", vec![doc]),
    ];
    for (command, operands) in commands {
        let why = refusal(run(&mut app, command, &operands));
        assert!(why.contains(HELD_REASON), "{command}: {why}");
        assert_eq!(diagram(&app, &path), before, "{command} changed it");
    }
    assert_eq!(stacks(&app, &path), (1, 1));
    use EditKind::{Edit, Redo, Undo};
    assert_eq!(asked(&book, &path), [Edit, Edit, Edit, Undo, Redo]);
}

/// A generate or an applied regenerate writes the `.snxblk` on disk: a held
/// file is not run over and keeps its bytes.
#[test]
fn a_held_diagram_file_is_not_generated_over_or_regenerated() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let (host, book) = holder_host();
    let mut app = app_on(dir.path()).with_extensions(host);
    let project = format!("document={}", dir.path().join("ProjectA.snxprj").display());
    let generated = run(&mut app, "generate_block_diagram", &[project.as_str()]);
    assert!(
        matches!(generated, CommandOutcome::Answered(_)),
        "{generated:?}"
    );
    let file = dir.path().join("ProjectA.snxblk");
    let bytes = std::fs::read(&file).expect("generated");
    hold(&book, &file);
    for (id, extra) in [
        ("generate_block_diagram", "overwrite=true"),
        ("regenerate_block_diagram", "apply=true"),
    ] {
        let why = refusal(run(&mut app, id, &[project.as_str(), extra]));
        assert!(why.contains(HELD_REASON), "{id}: {why}");
    }
    assert_eq!(
        std::fs::read(&file).expect("kept"),
        bytes,
        "nothing written"
    );
    // A regenerate that only lists its changes writes nothing: not asked.
    let listed = run(&mut app, "regenerate_block_diagram", &[project.as_str()]);
    assert!(matches!(listed, CommandOutcome::Answered(_)), "{listed:?}");
}

/// `(command, origin)` of each step `query_provenance` lists for `path`.
fn provenance(app: &mut Signex, path: &Path) -> Vec<Value> {
    let doc = format!("document={}", path.display());
    let CommandOutcome::Answered(answer) = run(app, "query_provenance", &[&doc]) else {
        panic!("query_provenance did not answer");
    };
    answer["steps"].as_array().expect("steps").clone()
}

fn made_by(step: &Value) -> (Option<&str>, &str, &str) {
    (
        step["command"].as_str(),
        step["origin"].as_str().unwrap_or_default(),
        step["history"].as_str().unwrap_or_default(),
    )
}

fn ids_of(step: &Value, list: &str, kind: &str) -> Vec<String> {
    (step[list].as_array().into_iter().flatten())
        .filter(|object| object["kind"] == kind)
        .filter_map(|object| object["id"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn query_provenance_lists_a_diagrams_steps_by_who_made_them() {
    let dir = tempfile::tempdir().expect("dir");
    let mut app = app_on(dir.path());
    let project = app.document_state.projects[0].id;
    let path = app
        .new_block_diagram_in(project, Some(PROVENANCE_NAME))
        .expect("a new diagram");
    // A toolbar click: no command, from the window.
    let _ = send(&mut app, &path, TabEvent::AddBlockPressed);
    let first = diagram(&app, &path).blocks[0].id;
    // A CLI request, stamped as the request path stamps it.
    let cli = Arc::new(StepProvenance {
        command: "block_add".to_string(),
        operands: vec![("name".to_string(), "B".to_string())],
        origin: StepOrigin::Cli,
        client: None,
        rule: "ceiling-holds",
    });
    let doc = format!("document={}", path.display());
    let outcome = app.stamped(&cli, |app| run(app, "block_add", &[&doc, "name=B"]));
    let CommandOutcome::Answered(made) = outcome else {
        panic!("block_add: {outcome:?}");
    };
    let second = made["id"].as_str().expect("an id").to_string();

    let steps = provenance(&mut app, &path);
    assert_eq!(steps.len(), 2, "{steps:?}");
    assert_eq!(made_by(&steps[0]), (None, "window", "block_diagram"));
    assert_eq!(ids_of(&steps[0], "added", "block"), [first.to_string()]);
    assert_eq!(
        made_by(&steps[1]),
        (Some("block_add"), "cli", "block_diagram")
    );
    assert_eq!(steps[1]["operands"]["name"], "B");
    assert_eq!(
        ids_of(&steps[1], "added", "block"),
        std::slice::from_ref(&second)
    );

    // Undo takes the request's step off the list; redo brings it back with
    // its command.
    let _ = send(&mut app, &path, TabEvent::UndoPressed);
    let steps = provenance(&mut app, &path);
    assert_eq!(steps.len(), 1, "{steps:?}");
    assert_eq!(made_by(&steps[0]).0, None);
    let _ = send(&mut app, &path, TabEvent::RedoPressed);
    let steps = provenance(&mut app, &path);
    assert_eq!(steps.len(), 2, "{steps:?}");
    assert_eq!(made_by(&steps[1]).0, Some("block_add"));

    // A port added from the toolbar is a port added to its block.
    let _ = send(
        &mut app,
        &path,
        TabEvent::ItemPicked {
            item: Some(DiagramItem::Block(first)),
            add: false,
        },
    );
    let _ = send(&mut app, &path, TabEvent::AddPortPressed);
    let steps = provenance(&mut app, &path);
    let port = &steps[2];
    assert_eq!(made_by(port), (None, "window", "block_diagram"));
    assert_eq!(ids_of(port, "changed", "block"), [first.to_string()]);
    assert_eq!(ids_of(port, "added", "port").len(), 1, "{port}");
    assert!(Uuid::parse_str(&ids_of(port, "added", "port")[0]).is_ok());
}
