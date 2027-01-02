//! An export told to replace the file at its target agreed to the file there
//! was then. After a branch switch another one may be there: the export writes
//! to a free name and leaves a file as it is (#4445).

use std::path::{Path, PathBuf};

use iced::Task;
use signex_notebook::generate::generated_path;

use super::super::{AFTER, BOARD, CLOSED, OPEN, PROJECT, Scene, answered, brought_by, refused};
use super::super::{closed_sheet, write_branch, write_sheet};
use super::{Export, LATER, OUT, export, went_through};
use crate::app::Message;
use crate::app::command::{CommandArgs, CommandOutcome};

const GENERATE: &str = "generate_design_notebook";

/// What is at the target before the export writes.
const THEIRS: &[u8] = b"theirs";

/// The exports that replace a file only when told to.
fn replacing() -> impl Iterator<Item = Export> {
    std::iter::once(export("export_board_pdf", BOARD, "board.pdf")).chain(LATER)
}

/// The operand that tells `export` to replace a file.
fn permission(export: &Export) -> &'static str {
    match export.id {
        GENERATE => "update=true",
        _ => "overwrite=true",
    }
}

fn target(scene: &Scene, export: &Export) -> PathBuf {
    match export.file {
        Some(file) => scene.folder.join(OUT).join(file),
        None => scene.folder.join(generated_path()),
    }
}

pub(super) fn put_a_file_at(path: &Path) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("make the folder");
    std::fs::write(path, THEIRS).expect("write the file");
}

pub(super) fn is_theirs(path: &Path) -> bool {
    std::fs::read(path).expect("read the file") == THEIRS
}

impl Scene {
    /// [`Scene::export`], told to replace a file at its target.
    fn export_replacing(&mut self, export: &Export) -> (CommandOutcome, Task<Message>) {
        let (command, args) = self.export_command(export);
        let given = args.operand_texts().iter();
        let mut operands: Vec<String> =
            given.map(|(name, text)| format!("{name}={text}")).collect();
        operands.push(permission(export).to_string());
        let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        self.app.run_operands(&command, &args)
    }

    /// The checkout that runs writes the other branch and ends.
    fn end_switch(&mut self) -> Task<Message> {
        write_branch(&self.folder, AFTER);
        self.land_switch(&[OPEN, CLOSED])
    }
}

/// The refusal names the file and does not ask for what was given.
fn assert_asks_to_look_again(export: &Export, outcome: CommandOutcome, target: &Path) {
    let id = export.id;
    let text = refused(id, outcome);
    let name = target.file_name().expect("a name").to_string_lossy();
    assert!(text.contains("the branch changed"), "{id}: {text}");
    assert!(text.contains(&*name), "{id}: {text}");
    assert!(!text.contains("=true"), "{id}: {text}");
    assert!(is_theirs(target), "`{id}` replaced the file");
}

/// The checkout had started when it was asked for, and brings the file.
#[test]
fn an_export_asked_for_during_a_checkout_leaves_the_file_the_switch_brought() {
    for export in replacing() {
        let mut scene = Scene::exporting();
        let target = target(&scene, &export);
        scene.begin_switch();
        let asked = scene.export_replacing(&export);
        assert!(scene.is_waiting(), "`{}` did not wait", export.id);

        put_a_file_at(&target);
        let reloads = scene.end_switch();
        let outcome = scene.outcome(asked, reloads);

        assert_asks_to_look_again(&export, outcome, &target);
        assert!(scene.app.agent.readings.is_empty(), "{}", export.id);
    }
}

#[test]
fn an_export_started_again_after_a_switch_leaves_the_file_there() {
    for export in LATER {
        let mut scene = Scene::exporting();
        let target = target(&scene, &export);
        put_a_file_at(&target);
        let (asked, work) = scene.export_replacing(&export);
        let made = brought_by(work);
        let reloads = scene.switch();

        let left = scene.report(made);
        let outcome = scene.outcome((asked, left), reloads);

        assert_asks_to_look_again(&export, outcome, &target);
    }
}

#[test]
fn an_export_that_waited_for_a_switch_writes_to_a_free_name() {
    for export in replacing() {
        let id = export.id;
        let mut scene = Scene::exporting();
        let target = target(&scene, &export);
        put_a_file_at(&target);
        scene.begin_switch();
        let asked = scene.export_replacing(&export);

        std::fs::remove_file(&target).expect("the other branch has no such file");
        let reloads = scene.end_switch();
        let outcome = scene.outcome(asked, reloads);

        went_through(id, &outcome);
        assert!(target.is_file(), "`{id}` wrote nothing");
    }
}

/// The switch had landed when it was asked for: it waits for a reload only.
#[test]
fn an_export_that_waited_for_a_reload_only_replaces_the_file() {
    for export in replacing() {
        let id = export.id;
        let mut scene = Scene::exporting();
        let target = target(&scene, &export);
        put_a_file_at(&target);
        let reloads = scene.switch();
        let asked = scene.export_replacing(&export);
        assert!(scene.is_waiting(), "`{id}` did not wait: {:?}", asked.0);

        let outcome = scene.outcome(asked, reloads);

        went_through(id, &outcome);
        assert!(!is_theirs(&target), "`{id}` did not replace the file");
    }
}

#[test]
fn an_export_that_waited_for_a_switch_that_failed_replaces_the_file() {
    for export in replacing() {
        let id = export.id;
        let mut scene = Scene::exporting();
        let target = target(&scene, &export);
        put_a_file_at(&target);
        scene.begin_switch();
        let asked = scene.export_replacing(&export);

        let left = scene.refuse_switch();
        let outcome = scene.outcome(asked, left);

        went_through(id, &outcome);
        assert!(!is_theirs(&target), "`{id}` did not replace the file");
    }
}

/// Only the closed sheet differs, so nothing is read again after the switch.
#[test]
fn an_export_that_waited_for_a_switch_with_no_reload_leaves_the_file_there() {
    for export in replacing() {
        let mut scene = Scene::exporting();
        let target = target(&scene, &export);
        scene.begin_switch();
        let asked = scene.export_replacing(&export);

        put_a_file_at(&target);
        write_sheet(&scene.folder, CLOSED, closed_sheet(AFTER));
        let landed = scene.land_switch(&[CLOSED]);
        let outcome = scene.outcome(asked, landed);

        assert_asks_to_look_again(&export, outcome, &target);
    }
}

/// Without `path` the notebook PDF gets its name from the notebook.
#[test]
fn a_notebook_pdf_of_its_default_name_leaves_the_file_the_switch_brought() {
    let mut scene = Scene::exporting();
    let export = Export {
        id: "export_notebook_pdf",
        document: PROJECT,
        file: None,
        operand: None,
    };
    let asked = scene.export(&export);
    let answer = answered(export.id, scene.outcome(asked, Task::none()));
    let target = PathBuf::from(answer["path"].as_str().expect("the path"));
    scene.begin_switch();
    let asked = scene.export_replacing(&export);

    put_a_file_at(&target);
    let reloads = scene.end_switch();
    let outcome = scene.outcome(asked, reloads);

    assert_asks_to_look_again(&export, outcome, &target);
}
