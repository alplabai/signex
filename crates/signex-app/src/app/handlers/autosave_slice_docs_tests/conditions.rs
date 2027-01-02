//! The conditions the maintainer set for offering the copy of a document that
//! was never saved (DECISIONS, 2027-01-01, #4512). That the prompt shows the
//! date and the document is in `view/dialogs/autosave_recovery_tests.rs`, that
//! a recovered job starts nothing in `output_job/recovery_tests.rs`, and a new
//! project in the place of a deleted one in `project_ids.rs`.

use super::*;
use crate::app::block_diagram_sync::tests::{app_on, write_hierarchy};
use crate::app::state::{ModalId, WindowKind};
use crate::app::{ProjectCloseChoice, ProjectMsg, WindowMsg};

impl Bench {
    /// A run that made a new document, edited it once and was autosaved, then
    /// ended without a save. Returns the copy it left.
    fn crash_in_a_new_document(&self) -> Vec<u8> {
        let mut run = self.start();
        run.new_document();
        run.edit();
        run.tick();
        bytes(&self.copy())
    }
}

/// The project in `dir`, open beside the bench's own. Both have the same
/// name, so New gives their documents the same file name.
fn open_second_project(run: &mut Run<'_>, dir: &Path) {
    let mut other = app_workspace(&dir.to_string_lossy(), &[]);
    let mut project = other.document_state.projects.remove(0);
    let docs = &mut run.app.document_state;
    project.id = docs.mint_project_id();
    docs.projects.push(project);
}

/// New in the project at `index` of the open ones.
fn new_in_project(run: &mut Run<'_>, index: usize) {
    let docs = &mut run.app.document_state;
    docs.active_path = None;
    docs.active_project = Some(docs.projects[index].id);
    run.new_document();
}

/// Two open projects, one beside or inside the other, each with an unsaved
/// document of the same name: each gets its own back.
#[test]
fn each_of_two_projects_is_offered_its_own_copy_only() {
    for kind in KINDS {
        for second in ["q", "p/inner"] {
            let bench = Bench::empty(kind);
            let dir = bench.root.path().join(second);
            std::fs::create_dir(&dir).expect("the second project's folder");
            let own = bench.file();
            let other = bench.file_in(&dir);

            let mut run = bench.start();
            open_second_project(&mut run, &dir);
            new_in_project(&mut run, 0);
            run.edit();
            new_in_project(&mut run, 1);
            run.edit_at(other.clone());
            run.edit_at(other.clone());
            run.tick();
            drop(run);

            let mut run = bench.start();
            open_second_project(&mut run, &dir);
            new_in_project(&mut run, 1);
            assert_eq!(run.offered().as_ref(), Some(&other), "{kind:?} {second}");
            run.answer(RecoveryChoice::Restore);
            assert_eq!(run.shown_at(&other), 2, "{kind:?} {second}");
            new_in_project(&mut run, 0);
            assert_eq!(run.offered().as_ref(), Some(&own), "{kind:?} {second}");
            run.answer(RecoveryChoice::Restore);
            assert_eq!(run.shown_at(&own), 1, "{kind:?} {second}");
        }
    }
}

/// The copy of another project's document of the same name is not offered.
#[test]
fn a_copy_of_another_project_is_not_offered() {
    for kind in KINDS {
        for second in ["q", "p/inner"] {
            let bench = Bench::empty(kind);
            let copy = bench.crash_in_a_new_document();
            let dir = bench.root.path().join(second);
            std::fs::create_dir(&dir).expect("the second project's folder");

            let mut run = bench.start();
            open_second_project(&mut run, &dir);
            new_in_project(&mut run, 1);

            assert_eq!(run.offered(), None, "{kind:?} {second}");
            assert_eq!(bytes(&bench.copy()), copy, "{kind:?} {second}");
        }
    }
}

/// A diagram and a job of one project have the same name but for the
/// extension; the copy of one is not offered to the other, nor to the
/// project's notebook.
#[test]
fn a_copy_of_the_other_kind_is_not_offered() {
    for (kind, other) in [
        (Kind::Diagram, Kind::Job),
        (Kind::Job, Kind::Diagram),
        (Kind::Job, Kind::Notebook),
        (Kind::Notebook, Kind::Diagram),
    ] {
        let mut bench = Bench::empty(kind);
        let copy = bench.crash_in_a_new_document();
        let left = bench.copy();
        bench.kind = other;
        let mut run = bench.start();
        run.new_document();
        assert_eq!(run.offered(), None, "{other:?}");
        assert_eq!(bytes(&left), copy, "{other:?}");
    }
}

/// How the person leaves the prompt without Restore or Discard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Postponed {
    /// Not answered at all.
    No,
    /// Decide later, which Esc and the close button send too.
    DecideLater,
    /// The close button of the prompt's own window.
    WindowClosed,
}

/// What ends the session of the document after that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    TabClosed,
    ProjectClosed,
    AppQuit,
}

fn postpone(run: &mut Run<'_>, how: Postponed) {
    match how {
        Postponed::No => return,
        Postponed::DecideLater => run.answer(RecoveryChoice::Later),
        Postponed::WindowClosed => {
            let id = iced::window::Id::unique();
            let prompt = WindowKind::DetachedModal(ModalId::AutosaveRecovery);
            run.app.ui_state.windows.insert(id, prompt);
            run.send(Message::Window(WindowMsg::WindowCloseRequested(id)));
        }
    }
    assert_eq!(run.offered(), None, "{how:?}: answered");
}

fn end(run: &mut Run<'_>, how: Ended) {
    let discard = ProjectCloseChoice::DiscardAll;
    match how {
        Ended::TabClosed => run.close(),
        Ended::ProjectClosed => {
            let task = run.app.close_active_project();
            settle_task(&mut run.app, task);
            if run.app.ui_state.project_close_confirm.is_some() {
                run.send(Message::Project(ProjectMsg::CloseConfirm(discard)));
            }
            assert!(run.app.document_state.projects.is_empty(), "it closed");
        }
        Ended::AppQuit => {
            run.send(Message::Window(WindowMsg::QuitRequested));
            if run.app.ui_state.app_quit_confirm.is_some() {
                run.send(Message::Project(ProjectMsg::AppQuitConfirm(discard)));
            }
            let prompt = &run.app.ui_state.app_quit_confirm;
            assert!(prompt.is_none(), "the quit went on");
        }
    }
}

/// Only Discard, a save of what was restored, or the discard of it removes a
/// copy. Leaving the prompt in any other way keeps it as it was, with edits
/// made in the document after that or not, and the next run offers it again.
#[test]
fn a_copy_nobody_answered_for_stays_and_is_offered_again() {
    let hows = [
        Postponed::No,
        Postponed::DecideLater,
        Postponed::WindowClosed,
    ];
    let ends = [Ended::TabClosed, Ended::ProjectClosed, Ended::AppQuit];
    for kind in KINDS {
        for postponed in hows {
            for ended in ends {
                let what = format!("{kind:?}, {postponed:?}, {ended:?}");
                let bench = Bench::empty(kind);
                let copy = bench.crash_in_a_new_document();
                let mut run = bench.start();
                run.new_document();
                assert_eq!(run.offered(), Some(bench.file()), "{what}");

                postpone(&mut run, postponed);
                assert_eq!(bytes(&bench.copy()), copy, "{what}: postponed");
                if postponed != Postponed::No {
                    run.edit();
                    run.edit();
                }
                run.tick();
                end(&mut run, ended);
                run.tick();
                assert_eq!(bytes(&bench.copy()), copy, "{what}: ended");
                drop(run);

                let mut run = bench.start();
                run.new_document();
                assert_eq!(run.offered(), Some(bench.file()), "{what}: again");
            }
        }
    }
}

/// The same for a document that has a file.
#[test]
fn a_copy_of_a_saved_document_nobody_answered_for_stays_too() {
    for kind in KINDS {
        for postponed in [Postponed::No, Postponed::DecideLater] {
            for ended in [Ended::TabClosed, Ended::ProjectClosed, Ended::AppQuit] {
                let what = format!("{kind:?}, {postponed:?}, {ended:?}");
                let bench = Bench::saved(kind);
                bench.crash_after_an_edit();
                let copy = bytes(&bench.copy());
                let mut run = bench.run();
                postpone(&mut run, postponed);
                end(&mut run, ended);
                assert_eq!(bytes(&bench.copy()), copy, "{what}");
                drop(run);

                let run = bench.run();
                assert_eq!(run.offered(), Some(bench.file()), "{what}: again");
            }
        }
    }
}

/// Edits made in the new document before the answer, or while the copy is
/// read, stay. It says so, and the copy is on offer again.
#[test]
fn a_new_document_that_was_edited_is_not_replaced() {
    for kind in KINDS {
        for while_reading in [false, true] {
            let what = format!("{kind:?}, while reading: {while_reading}");
            let bench = Bench::empty(kind);
            let copy = bench.crash_in_a_new_document();
            let mut run = bench.start();
            run.new_document();
            if !while_reading {
                run.edit();
                run.edit();
            }
            let restore = AutosaveMsg::Recovery(RecoveryChoice::Restore);
            let reading = run.app.update(Message::Autosave(restore));
            if while_reading {
                run.edit();
                run.edit();
            }
            settle_task(&mut run.app, reading);

            assert_eq!(run.shown(), 2, "{what}");
            let notice = &run.app.document_view.error_notice;
            assert!(notice.is_some(), "{what}: it says so");
            assert_eq!(run.offered(), Some(bench.file()), "{what}");
            run.tick();
            assert_eq!(bytes(&bench.copy()), copy, "{what}");
        }
    }
}

/// A run in a project of one sheet, with the diagram New made of it.
fn with_a_filled_diagram(bench: &Bench) -> Run<'_> {
    let mut app = app_on(&bench.project());
    (app.document_state.autosave).set_dir(Some(bench.recovery()));
    app.ui_state.autosave_enabled = true;
    let mut run = Run { app, bench };
    run.new_document();
    assert_eq!(run.shown(), 1, "filled from the sheets");
    run
}

/// New fills a diagram from the sheets. That is no person's edit: it is not
/// copied, and a copy goes in over it as one undo step.
#[test]
fn what_new_puts_in_a_diagram_is_not_an_edit() {
    let bench = Bench::empty(Kind::Diagram);
    write_hierarchy(&bench.project(), &[("MCU", "mcu.snxsch")]);
    let mut run = with_a_filled_diagram(&bench);
    run.tick();
    assert!(!bench.copy().exists(), "untouched");
    run.edit();
    run.tick();
    assert!(bench.copy().is_file());
    drop(run);

    let mut run = with_a_filled_diagram(&bench);
    assert_eq!(run.offered(), Some(bench.file()));
    run.answer(RecoveryChoice::Restore);
    assert_eq!(run.shown(), 2);

    run.send(BlockDiagramMsg::Tab {
        path: bench.file(),
        event: TabEvent::UndoPressed,
    });
    assert_eq!(run.shown(), 1, "what New made");
}
