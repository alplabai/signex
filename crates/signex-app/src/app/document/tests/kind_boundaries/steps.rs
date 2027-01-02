//! What each kind of document does at Undo and Redo, by its window and by
//! `undo document=..`, and who a save by path runs for.

use signex_commands::admission::Subject;
use signex_engine::pcb::BoardCommand;
use signex_i18n::RenderTranslatable;

use super::{ALL, Doc, World};
use crate::app::agent::Origin;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document::{DocumentKey, UndoTarget};
use crate::app::state::document_kinds::{
    agent_steps_at, document_kind_at, document_kind_shown, in_reverse_order, step_histories,
};
use crate::app::{FileMsg, Message, Signex};
#[cfg(unix)]
use crate::diagnostics::DiagnosticLevel;
use crate::io_ports::HeadlessAnswers;
use crate::keymap::AppCommandId;
use crate::library::messages::{LibraryMessage, PrimitiveEdit};
#[cfg(unix)]
use crate::test_scope::OwnLines;

/// The kinds with a [`DocumentKey`]; a notebook, a report and an Export Job
/// have no undo by document.
pub(super) const KEYED: [Doc; 7] = [
    Doc::Sheet,
    Doc::Board,
    Doc::Symbol,
    Doc::Footprint,
    Doc::Diagram,
    Doc::Project,
    Doc::Row,
];

/// The document `key` names. No wildcard arm: a new [`DocumentKey`] stops the
/// build here, and its document belongs in [`KEYED`] too.
fn doc_of(key: &DocumentKey) -> Doc {
    match key {
        DocumentKey::Schematic(_) => Doc::Sheet,
        DocumentKey::Pcb(_) => Doc::Board,
        DocumentKey::Symbol(_) => Doc::Symbol,
        DocumentKey::Footprint(_) => Doc::Footprint,
        DocumentKey::BlockDiagram(_) => Doc::Diagram,
        DocumentKey::Row(_) => Doc::Row,
        DocumentKey::Project(_) => Doc::Project,
    }
}

impl World {
    pub(super) fn key(&self, doc: Doc) -> DocumentKey {
        let docs = &self.app.document_state;
        match doc {
            Doc::Row => DocumentKey::Row(docs.row_drafts.keys().next().expect("a row").clone()),
            _ => (docs.document_key_for_path(&self.path(doc))).expect("the kind has a key"),
        }
    }

    fn availability(&self, doc: Doc) -> (bool, bool) {
        let target = UndoTarget::Document(self.key(doc));
        self.app.undo_availability(&target)
    }

    /// The other kinds' histories, none of which `doc`'s step may move.
    fn others(&self, doc: Doc) -> Vec<(Doc, (bool, bool))> {
        (KEYED.into_iter())
            .filter(|other| *other != doc)
            .map(|other| (other, self.availability(other)))
            .collect()
    }

    /// Show `doc`'s tab, as a window that steps it does.
    pub(super) fn show(&mut self, doc: Doc) {
        let path = self.path(doc);
        let index = self.tab_of(doc);
        let docs = &mut self.app.document_state;
        docs.active_tab = index;
        docs.active_path = (doc == Doc::Sheet).then_some(path);
    }

    /// Give `doc` one undo step.
    pub(super) fn give_step(&mut self, doc: Doc) {
        let path = self.path(doc);
        let docs = &mut self.app.document_state;
        match doc {
            Doc::Sheet => {
                let engine = docs.engines.get_mut(&path).unwrap();
                let document = Box::new(engine.document().clone());
                let replace = signex_engine::Command::ReplaceDocument { document };
                engine.execute(replace).unwrap();
            }
            Doc::Board => {
                let mut board = docs.pcb_board(&path).unwrap().clone();
                board.thickness = 0.8;
                let board = Box::new(board);
                let replace = vec![BoardCommand::ReplaceBoard { board }];
                (self.app.execute_board_commands(&path, replace, None)).expect("the edit runs");
            }
            Doc::Symbol => {
                let editor = docs.symbol_editors.get_mut(&path).unwrap();
                let before = editor.snapshot();
                editor.commit_history(before);
            }
            Doc::Footprint => {
                (docs.footprint_editors.get_mut(&path).unwrap()).push_history();
            }
            Doc::Diagram => {
                let editor = docs.block_diagrams.editors.get_mut(&path).unwrap();
                let before = editor.diagram.clone();
                editor.record(before, 100);
            }
            Doc::Project => {
                docs.active_project = Some(docs.projects[0].id);
                let _ = self.app.handle_store_erc_rules_in_project();
            }
            Doc::Row => {
                let DocumentKey::Row(address) = self.key(doc) else {
                    unreachable!("a row's key");
                };
                let mut row = self.app.row_editor_mut(&address).unwrap();
                crate::library::component_preview::apply_inline_edit(
                    &mut row,
                    crate::library::messages::EditorMsg::SetLifecycle(
                        signex_library::LifecycleState::Released,
                    ),
                );
            }
            Doc::Notebook | Doc::Report | Doc::Job => unreachable!("no key"),
        }
    }

    /// How an operand names `doc`: by its id, else by its path.
    pub(super) fn named(&self, doc: Doc) -> String {
        let key = self.key(doc);
        let entries = self.app.all_document_entries();
        let entry = (entries
            .iter()
            .find(|entry| entry.key.as_ref() == Some(&key)))
        .unwrap_or_else(|| panic!("{doc:?} is listed"));
        match (&entry.id, &entry.path) {
            (Some(id), _) => id.to_string(),
            (None, Some(path)) => path.display().to_string(),
            (None, None) => panic!("{doc:?} has neither an id nor a path"),
        }
    }

    /// `undo` or `redo` with `doc` as its `document`; the reason when it is
    /// refused.
    fn step_by_command(&mut self, doc: Doc, command: &str) -> Result<(), String> {
        let named = self.named(doc);
        let command = AppCommandId::new(command).unwrap();
        let operand = format!("document={named}");
        let args = CommandArgs::parse_operands(&command, &[&operand]).expect("it parses");
        match self.app.run_operands(&command, &args).0 {
            CommandOutcome::Ran => Ok(()),
            CommandOutcome::Disabled { reason } => Err(reason.render_en_us()),
            other => panic!("{doc:?}: {other:?}"),
        }
    }
}

/// Every key has a history today, so exactly one kind answers for it: none
/// would show Undo and Redo greyed with nothing said.
#[test]
fn one_kind_answers_the_steps_of_every_key() {
    for doc in KEYED {
        let mut world = World::new();
        world.show(doc);
        let key = world.key(doc);
        assert_eq!(doc_of(&key), doc);
        let app = &mut world.app;
        let offered = step_histories()
            .filter(|kind| kind.availability(app, &key).is_some())
            .count();
        let stepped = step_histories()
            .filter(|kind| kind.step(app, &key, true).is_some())
            .count();
        let by_command = step_histories()
            .filter(|kind| kind.step_by_command(app, &key, "d", true).is_some())
            .count();
        assert_eq!([offered, stepped, by_command], [1, 1, 1], "{doc:?}");
    }
}

/// A diagram from a newer minor keeps the step it has.
#[test]
fn a_read_only_diagram_takes_no_step() {
    let mut world = World::new();
    world.give_step(Doc::Diagram);
    let (path, key) = (world.path(Doc::Diagram), world.key(Doc::Diagram));
    let editors = &mut world.app.document_state.block_diagrams.editors;
    editors.get_mut(&path).unwrap().token = "snxblk/1.99".into();

    assert_eq!(world.availability(Doc::Diagram), (false, false));
    let target = UndoTarget::Document(key);
    assert!(!world.app.step_undo_target(&target, true));
    assert_eq!(
        world.step_by_command(Doc::Diagram, "undo"),
        Err("Nothing to undo in this diagram.".into())
    );
    let editor = &world.app.document_state.block_diagrams.editors[&path];
    assert_eq!((editor.undo.len(), editor.redo.len()), (1, 0));
}

#[test]
fn a_document_without_a_step_offers_none() {
    let world = World::new();
    for doc in KEYED {
        assert_eq!(world.availability(doc), (false, false), "{doc:?}");
    }
}

#[test]
fn a_step_moves_the_history_of_its_own_document_only() {
    for doc in KEYED {
        let mut world = World::new();
        world.show(doc);
        world.give_step(doc);
        let others = world.others(doc);
        let target = UndoTarget::Document(world.key(doc));

        assert_eq!(world.availability(doc), (true, false), "{doc:?}");
        assert!(!world.app.step_undo_target(&target, false), "{doc:?}: redo");
        assert!(world.app.step_undo_target(&target, true), "{doc:?}: undo");
        assert_eq!(world.availability(doc), (false, true), "{doc:?}");
        assert!(world.app.step_undo_target(&target, false), "{doc:?}: redo");
        assert_eq!(world.availability(doc), (true, false), "{doc:?}");
        assert_eq!(world.others(doc), others, "{doc:?}");
    }
}

/// A board whose tab closed with unsaved edits is only kept for its save.
#[test]
fn a_parked_board_offers_no_step() {
    let mut world = World::new();
    world.give_step(Doc::Board);
    let _ = world.app.close_tab_parking_dirty(world.tab_of(Doc::Board));
    assert_eq!(world.availability(Doc::Board), (false, false));
    assert_eq!(
        world.step_by_command(Doc::Board, "undo"),
        Err("b is closed with unsaved edits kept for saving; reopen it to undo".into())
    );
}

#[test]
fn a_step_by_document_answers_what_each_kind_answers() {
    for doc in KEYED {
        let mut world = World::new();
        let nothing = match doc {
            Doc::Diagram => [
                "Nothing to undo in this diagram.",
                "Nothing to redo in this diagram.",
            ],
            _ => ["Nothing to undo", "Nothing to redo"],
        };
        for (command, reason) in ["undo", "redo"].into_iter().zip(nothing) {
            let refused = world.step_by_command(doc, command);
            assert_eq!(refused, Err(reason.into()), "{doc:?} {command}");
        }

        world.give_step(doc);
        let took = world.step_by_command(doc, "undo");
        match doc {
            Doc::Footprint | Doc::Row => {
                let why = took.expect_err("no undo by document");
                let reason = ": undo by document is not available for that kind yet";
                assert!(why.ends_with(reason), "{doc:?}: {why}");
                assert_eq!(world.availability(doc), (true, false), "{doc:?}");
            }
            _ => {
                assert_eq!(took, Ok(()), "{doc:?}");
                assert_eq!(world.availability(doc), (false, true), "{doc:?}");
                assert_eq!(world.step_by_command(doc, "redo"), Ok(()), "{doc:?}");
                assert_eq!(world.availability(doc), (true, false), "{doc:?}");
            }
        }
    }
}

/// Run `task` and what follows it to the end: who each ended save of a
/// sheet, a draft or a project ran for, in order.
fn askers(app: &mut Signex, task: iced::Task<Message>) -> Vec<Subject> {
    use crate::app::handlers::document_files::PortSaveMsg;
    let mut askers = Vec::new();
    let mut tasks = vec![task];
    while let Some(task) = tasks.pop() {
        for message in crate::persist::run_task::outputs(task) {
            match &message {
                Message::File(FileMsg::PortSave(
                    PortSaveMsg::Ended { asked_by, .. }
                    | PortSaveMsg::ProjectEnded { asked_by, .. },
                )) => askers.push(asked_by.clone()),
                Message::File(FileMsg::PrimitiveSaved(done)) => askers.push(done.asked_by.clone()),
                _ => {}
            }
            tasks.push(app.update(message));
        }
    }
    askers
}

/// The person's save runs; the agent's, asked meanwhile, waits behind it and
/// still runs for the agent.
#[test]
fn a_save_by_path_that_waits_runs_for_who_asked() {
    for doc in [Doc::Sheet, Doc::Symbol, Doc::Footprint, Doc::Project] {
        let mut world = World::on_disk();
        let path = world.path(doc);
        let app = &mut world.app;
        let first = app.begin_document_path_save(&path).expect("it starts");
        let agent = Origin::agent(None);
        let waiting = app
            .with_origin(agent, |app| app.begin_document_path_save(&path))
            .expect("it waits");
        // An edit made meanwhile keeps the document unsaved for the second.
        world.give_step(doc);
        world.app.document_state.mark_document_dirty(&path);
        let app = &mut world.app;
        let ran_for = askers(app, iced::Task::batch([first, waiting]));
        let want = [app.window_subject(), app.agent_subject()];
        assert_eq!(ran_for, want, "{doc:?}");
    }
}

/// A kind saves for the subject it is handed, not for the one running now:
/// here the window's person runs and the subject is another.
#[test]
fn a_kind_saves_for_the_subject_it_is_handed() {
    for doc in [Doc::Sheet, Doc::Symbol, Doc::Footprint, Doc::Project] {
        let mut world = World::on_disk();
        let path = world.path(doc);
        let app = &mut world.app;
        let handed = app.agent_subject();
        let kind = document_kind_at(app, &path).expect("a kind holds it");
        let task = (kind.begin_path_save(app, &path, handed.clone())).expect("it starts");
        assert_eq!(askers(app, task), [handed], "{doc:?}");
    }
}

#[test]
fn a_tab_save_runs_whole_for_the_subject_it_is_handed() {
    for doc in [
        Doc::Sheet,
        Doc::Board,
        Doc::Symbol,
        Doc::Footprint,
        Doc::Project,
    ] {
        let mut world = World::on_disk();
        world.show(doc);
        let (index, path) = (world.tab_of(doc), world.path(doc));
        if matches!(doc, Doc::Symbol | Doc::Footprint) {
            // A draft with no file yet would ask where to save it.
            std::fs::create_dir(path.parent().expect("its library")).unwrap();
            let first = (world.app.begin_document_path_save(&path)).expect("it starts");
            askers(&mut world.app, first);
            assert!(path.exists(), "{doc:?}: the file is written");
            world.give_step(doc);
            world.app.document_state.mark_document_dirty(&path);
        }
        let app = &mut world.app;
        // Its dirty project is saved beside the document.
        app.document_state.active_project = Some(app.document_state.projects[0].id);
        let tab = app.document_state.tabs[index].kind.clone();
        let handed = app.agent_subject();
        let kind = document_kind_shown(&tab).expect("a kind shows it");
        let task = (kind.begin_tab_save(app, &tab, &path, handed.clone())).expect("it starts");
        // A Project tab saves the project alone.
        let writes = if doc == Doc::Project { 1 } else { 2 };
        assert_eq!(askers(app, task), vec![handed; writes], "{doc:?}");
    }
}

/// Whether saving the draft at `path` only asks where to save. Ctrl+S and the
/// editor's Save button have to answer the same; a write either one starts is
/// run to its end.
fn asks_where_to_save(app: &mut Signex, path: &std::path::Path) -> bool {
    let button = Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path: path.to_path_buf(),
        msg: PrimitiveEdit::Save,
    });
    let [by_key, by_button] = [None, Some(button)].map(|button| {
        let answers = HeadlessAnswers::default();
        answers.set("path", path.display().to_string());
        app.answer_window_dialogs(answers);
        let task = match button {
            Some(button) => app.update(button),
            None => app.save_active_document().expect("it starts"),
        };
        let sent = crate::persist::run_task::outputs(task);
        // The button's message also brings what every update adds.
        let asks = sent.iter().any(|message| {
            matches!(message, Message::File(FileMsg::SavePrimitiveAs { from_path, .. })
                if from_path.as_path() == path)
        });
        let writes = sent
            .iter()
            .any(|message| matches!(message, Message::File(FileMsg::PrimitiveSaved(_))));
        assert!(asks != writes, "it asks or it writes: {sent:?}");
        if writes {
            for message in sent {
                let next = app.update(message);
                askers(app, next);
            }
        }
        asks
    });
    assert_eq!(by_key, by_button, "both ways to save answer the same");
    by_key
}

/// Whether a file is there cannot be told: the save fails, and the dialog for
/// a draft without a file stays closed.
#[cfg(unix)]
#[test]
fn a_draft_whose_path_cannot_be_followed_fails_its_save_and_stays_unsaved() {
    let _ = crate::diagnostics::init_logging();
    for doc in [Doc::Symbol, Doc::Footprint] {
        let mut world = World::on_disk();
        world.show(doc);
        let path = world.path(doc);
        std::fs::create_dir(path.parent().expect("its library")).unwrap();
        std::os::unix::fs::symlink(&path, &path).unwrap();
        let app = &mut world.app;
        assert!(!asks_where_to_save(app, &path), "{doc:?}");
        let caught = OwnLines::begin();
        let task = app.save_active_document().expect("it starts");
        for message in crate::persist::run_task::outputs(task) {
            drop(app.update(message));
        }
        let name = path.file_name().unwrap().to_string_lossy();
        let said = caught.lines();
        assert!(
            (said.iter()).any(|e| e.level == DiagnosticLevel::Error && e.message.contains(&*name)),
            "{doc:?}: the person is told: {said:?}"
        );
        assert!(app.document_state.is_document_dirty(&path), "{doc:?}");
        let there = std::fs::symlink_metadata(&path).unwrap();
        assert!(there.is_symlink(), "{doc:?}: the link is not replaced");
    }
}

#[test]
fn a_draft_with_no_file_asks_where_to_save_and_one_with_a_file_is_written() {
    for doc in [Doc::Symbol, Doc::Footprint] {
        let mut world = World::on_disk();
        world.show(doc);
        let path = world.path(doc);
        std::fs::create_dir(path.parent().expect("its library")).unwrap();
        let app = &mut world.app;
        assert!(asks_where_to_save(app, &path), "{doc:?}: never written");
        assert!(!path.exists(), "{doc:?}: nothing is written");
        assert!(app.document_state.is_document_dirty(&path), "{doc:?}");

        let first = app.begin_document_path_save(&path).expect("it starts");
        askers(app, first);
        assert!(path.exists(), "{doc:?}: the file is written");
        world.give_step(doc);
        let app = &mut world.app;
        app.document_state.mark_document_dirty(&path);
        let task = app.save_active_document().expect("it starts");
        assert!(askers(app, task).contains(&app.window_subject()), "{doc:?}");
        assert!(!app.document_state.is_document_dirty(&path), "{doc:?}");

        std::fs::remove_file(&path).unwrap();
        app.document_state.mark_document_dirty(&path);
        assert!(asks_where_to_save(app, &path), "{doc:?}: deleted");
        assert!(!path.exists(), "{doc:?}: nothing is written");
        assert!(app.document_state.is_document_dirty(&path), "{doc:?}");
    }
}

/// The end of a diagram's save names nobody, so this one waits for its folder
/// and is asked who it waits for.
#[test]
fn a_diagram_tab_save_waits_for_the_subject_it_is_handed() {
    let mut world = World::on_disk();
    let (index, path) = (world.tab_of(Doc::Diagram), world.path(Doc::Diagram));
    let app = &mut world.app;
    let project = app.document_state.projects[0].id;
    app.agent.journal_binds_running.insert(project);
    let tab = app.document_state.tabs[index].kind.clone();
    let handed = app.agent_subject();
    let kind = document_kind_shown(&tab).expect("a kind shows it");
    let _ = (kind.begin_tab_save(app, &tab, &path, handed.clone())).expect("it waits");
    let waiting = app.document_state.document_saves.take_after_bind();
    assert_eq!(waiting, [((path, handed), None)]);
}

/// The contract of `save_active_document`: every write it begins runs for the
/// subject of the running command. It never runs under a command client's
/// origin today: its `save_document` is refused without a `document`
/// (`a_save_without_its_document_is_refused` on the socket,
/// `tests/headless_documents.rs` for a headless run).
#[test]
fn a_save_of_the_active_tab_runs_for_the_commands_subject() {
    for doc in [Doc::Sheet, Doc::Board, Doc::Project] {
        let mut world = World::on_disk();
        world.show(doc);
        let app = &mut world.app;
        app.document_state.active_project = Some(app.document_state.projects[0].id);
        let task = app
            .with_origin(Origin::agent(None), Signex::save_active_document)
            .expect("it starts");
        let writes = if doc == Doc::Project { 1 } else { 2 };
        let want = vec![app.agent_subject(); writes];
        assert_eq!(askers(app, task), want, "{doc:?}");
    }
}

#[test]
fn a_client_step_goes_back_on_a_sheet_and_a_board_only() {
    let world = World::new();
    for doc in ALL {
        let goes_back = agent_steps_at(&world.app, &world.path(doc)).is_some();
        assert_eq!(goes_back, matches!(doc, Doc::Sheet | Doc::Board), "{doc:?}");
    }
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn a_step_and_a_save_by_path_answer_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 13] = [
        a_draft_with_no_file_asks_where_to_save_and_one_with_a_file_is_written,
        one_kind_answers_the_steps_of_every_key,
        a_read_only_diagram_takes_no_step,
        a_kind_saves_for_the_subject_it_is_handed,
        a_tab_save_runs_whole_for_the_subject_it_is_handed,
        a_diagram_tab_save_waits_for_the_subject_it_is_handed,
        a_save_of_the_active_tab_runs_for_the_commands_subject,
        a_client_step_goes_back_on_a_sheet_and_a_board_only,
        a_document_without_a_step_offers_none,
        a_step_moves_the_history_of_its_own_document_only,
        a_parked_board_offers_no_step,
        a_step_by_document_answers_what_each_kind_answers,
        a_save_by_path_that_waits_runs_for_who_asked,
    ];
    for check in checks {
        in_reverse_order(check);
    }
    assert_eq!(ALL.len(), KEYED.len() + 3, "a new kind joins one list");
}
