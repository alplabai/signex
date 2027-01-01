//! What a generate or a regenerate writes goes through the document store
//! (write-ledger.md, Stage D): over nothing for a new diagram, over the
//! version it was merged into for a regenerate, over the version the run
//! found for an overwrite, and not at all in a project whose folder is not
//! bound or under a diagram open in a tab.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable as _;
use signex_types::block_diagram::read_block_diagram;

use super::BlockDiagramSyncMsg;
use super::tests::{app_on, headless, write_hierarchy};
use crate::app::block_diagram::{BlockDiagramMsg, TabEvent};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::persist::run_task::outputs;

fn project_operand(dir: &std::path::Path) -> String {
    format!("document={}", dir.join("ProjectA.snxprj").display())
}

/// Generate makes the file, refuses it when it is there, and replaces it
/// with `overwrite`; an applied regenerate writes over what it read.
#[test]
fn generate_and_regenerate_write_the_diagram() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let mut app = app_on(dir.path());
    let project = project_operand(dir.path());
    let file = dir.path().join("ProjectA.snxblk");
    let blocks = || read_block_diagram(&file).expect("written").diagram.blocks;

    let made = headless(&mut app, "generate_block_diagram", &[&project]);
    assert!(matches!(made, CommandOutcome::Answered(_)), "{made:?}");
    assert_eq!(blocks().len(), 1);
    let again = headless(&mut app, "generate_block_diagram", &[&project]);
    assert!(
        matches!(again, CommandOutcome::Disabled { .. }),
        "{again:?}"
    );

    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch"), ("Beta", "b.snxsch")]);
    let operands = [project.as_str(), "apply=true"];
    let applied = headless(&mut app, "regenerate_block_diagram", &operands);
    let CommandOutcome::Answered(answer) = applied else {
        panic!("{applied:?}");
    };
    assert_eq!(answer["written"], true, "{answer}");
    assert_eq!(blocks().len(), 2);

    std::fs::write(&file, "theirs").expect("another file there");
    let operands = [project.as_str(), "overwrite=true"];
    let replaced = headless(&mut app, "generate_block_diagram", &operands);
    assert!(
        matches!(replaced, CommandOutcome::Answered(_)),
        "{replaced:?}"
    );
    assert_eq!(blocks().len(), 2);
}

/// A project with a generated diagram, and a `generate_block_diagram
/// overwrite=true` of it over a changed hierarchy, run up to its landing.
struct Running {
    app: Signex,
    file: PathBuf,
    /// The bytes of the diagram when the run started.
    before: Vec<u8>,
    ticket: u64,
    derived: Vec<Message>,
}

impl Running {
    fn overwrite(dir: &Path, has_file: bool) -> Self {
        write_hierarchy(dir, &[("Alpha", "a.snxsch")]);
        let mut app = app_on(dir);
        let project = project_operand(dir);
        let file = dir.join("ProjectA.snxblk");
        if has_file {
            let made = headless(&mut app, "generate_block_diagram", &[&project]);
            assert!(matches!(made, CommandOutcome::Answered(_)), "{made:?}");
        }
        let before = std::fs::read(&file).unwrap_or_default();
        write_hierarchy(dir, &[("Alpha", "a.snxsch"), ("Beta", "b.snxsch")]);
        let command = AppCommandId::new("generate_block_diagram").expect("catalog id");
        let operands = [project.as_str(), "overwrite=true"];
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        let (outcome, run) = app.run_operands(&command, &args);
        let CommandOutcome::Deferred { ticket } = outcome else {
            panic!("{outcome:?}");
        };
        Self {
            derived: outputs(run),
            app,
            file,
            before,
            ticket,
        }
    }

    /// The person opens the diagram, adds a block and saves it.
    fn open_edit_and_save(&mut self) -> Vec<u8> {
        let task = self.app.open_block_diagram_file(self.file.clone());
        settle(&mut self.app, task);
        for event in [TabEvent::AddBlockPressed, TabEvent::SavePressed] {
            let path = self.file.clone();
            let task = (self.app).update(Message::from(BlockDiagramMsg::Tab { path, event }));
            settle(&mut self.app, task);
        }
        assert!(!self.app.document_state.is_document_dirty(&self.file));
        let theirs = std::fs::read(&self.file).expect("saved");
        assert_ne!(theirs, self.before, "the person's block is in the file");
        theirs
    }

    /// The run lands: what its caller is answered.
    fn land(&mut self) -> CommandOutcome {
        let landing: Vec<_> = (std::mem::take(&mut self.derived).into_iter())
            .map(|message| self.app.update(message))
            .collect();
        let (outcome, _) = self
            .app
            .settle_deferred(self.ticket, iced::Task::batch(landing));
        let held = &self.app.document_state.project_writes;
        assert!(held.is_empty(), "a folder rename may run again");
        outcome
    }

    fn land_refused(&mut self) -> String {
        let outcome = self.land();
        let CommandOutcome::Disabled { reason } = outcome else {
            panic!("{outcome:?}");
        };
        reason.render_en_us()
    }
}

/// A diagram opened, edited and saved while the run worked is not written
/// under (#4508).
#[test]
fn an_overwrite_never_writes_under_a_diagram_opened_during_the_run() {
    let dir = tempfile::tempdir().expect("dir");
    let mut run = Running::overwrite(dir.path(), true);
    let theirs = run.open_edit_and_save();

    let why = run.land_refused();

    assert!(why.contains("open in a tab"), "{why}");
    assert_eq!(std::fs::read(&run.file).expect("kept"), theirs);
}

/// The same with the tab closed again: `overwrite=true` held for the file as
/// it was when the run started (#4508).
#[test]
fn an_overwrite_never_replaces_a_version_saved_during_the_run() {
    let dir = tempfile::tempdir().expect("dir");
    let mut run = Running::overwrite(dir.path(), true);
    let theirs = run.open_edit_and_save();
    let tab = run.app.block_diagram_tab(&run.file).expect("its tab");
    let task = run.app.close_tab_now(tab);
    settle(&mut run.app, task);
    let editors = &run.app.document_state.block_diagrams.editors;
    assert!(editors.is_empty(), "the tab is closed");

    let why = run.land_refused();

    assert!(why.contains("after the run started"), "{why}");
    assert_eq!(std::fs::read(&run.file).expect("kept"), theirs);
}

/// A file that came or went during the run is another file than the one
/// `overwrite=true` was given for (#4508).
#[test]
fn an_overwrite_is_refused_when_the_file_came_or_went_during_the_run() {
    let dir = tempfile::tempdir().expect("dir");
    let mut run = Running::overwrite(dir.path(), false);
    std::fs::write(&run.file, "theirs").expect("a file there");
    let why = run.land_refused();
    assert!(why.contains("after the run started"), "{why}");
    assert_eq!(std::fs::read(&run.file).expect("kept"), b"theirs");

    let dir = tempfile::tempdir().expect("dir");
    let mut run = Running::overwrite(dir.path(), true);
    std::fs::remove_file(&run.file).expect("removed");
    let why = run.land_refused();
    assert!(why.contains("after the run started"), "{why}");
    assert!(!run.file.exists(), "the removed file stays removed");
}

/// A file no one touched is replaced, and so is made where there is none.
#[test]
fn an_overwrite_replaces_the_file_the_run_found() {
    for has_file in [true, false] {
        let dir = tempfile::tempdir().expect("dir");
        let mut run = Running::overwrite(dir.path(), has_file);
        let outcome = run.land();
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        let written = read_block_diagram(&run.file).expect("written").diagram;
        assert_eq!(written.blocks.len(), 2);
    }
}

/// While the project's folder is still being bound the file cannot be read
/// through the store: refused at the start, and the file is kept (#4508).
#[test]
fn an_overwrite_is_refused_while_its_project_is_being_opened() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let mut app = app_on(dir.path());
    let file = dir.path().join("ProjectA.snxblk");
    std::fs::write(&file, "theirs").expect("a file there");
    let id = app.document_state.projects[0].id;
    app.agent.journal_binds_running.insert(id);
    let project = project_operand(dir.path());
    let operands = [project.as_str(), "overwrite=true"];
    let refused = headless(&mut app, "generate_block_diagram", &operands);
    let CommandOutcome::Disabled { reason } = refused else {
        panic!("{refused:?}");
    };
    let why = reason.render_en_us();
    assert!(why.contains("run the command again"), "{why}");
    assert!(app.document_state.project_writes.is_empty());
    assert_eq!(std::fs::read(&file).expect("kept"), b"theirs");
}

/// A project whose folder is not bound: refused, and no file is made.
#[test]
fn a_generate_in_an_unbound_project_is_refused() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch"]);
    app.configure_ports(crate::configure::native::native_ports())
        .expect("every required port");
    let project = project_operand(dir.path());
    let refused = headless(&mut app, "generate_block_diagram", &[&project]);
    assert!(
        matches!(refused, CommandOutcome::Disabled { .. }),
        "{refused:?}"
    );
    assert!(!dir.path().join("ProjectA.snxblk").exists());
}

/// A file that appears while the sheets are read is not replaced.
#[test]
fn a_generate_never_replaces_a_file_that_appeared_meanwhile() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let mut app = app_on(dir.path());
    let file = dir.path().join("ProjectA.snxblk");
    let run = app.dispatch_block_diagram_sync_message(BlockDiagramSyncMsg::Requested {
        regenerate: false,
        apply: false,
    });
    let derived = outputs(run);
    std::fs::write(&file, "theirs").expect("a file there");
    for message in derived {
        let task = app.update(message);
        settle(&mut app, task);
    }
    assert_eq!(std::fs::read(&file).expect("kept"), b"theirs");
}
