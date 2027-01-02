//! The order a board's save asks its questions in. The project's folder is a
//! real one, bound; nothing is written to it.

use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;
use signex_engine::pcb::BoardEngine;
use signex_types::format::SnxPcb;
use signex_types::object_id::SequentialIds;

use super::{BoardSaveAnswers, BoardSaveWrite};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::PathOpId;
use crate::app::state::{
    CaseFold, DocumentState, LeftFolders, MovedProjectDir, SaveExpect, SaveRequest, SaveStep,
    SaveTurn, StoreAnswers,
};
use crate::persist::ContentHash;

/// A bound project with the edited board `board.snxpcb` in a tab.
struct Scene {
    docs: DocumentState,
    asked_by: Subject,
    board: PathBuf,
    dir: tempfile::TempDir,
}

/// What the app answers.
struct Answers {
    has_store: bool,
    is_binding: bool,
    left: Option<MovedProjectDir>,
}

const IDLE: Answers = Answers {
    has_store: true,
    is_binding: false,
    left: None,
};
const BARE: Answers = Answers {
    has_store: false,
    is_binding: false,
    left: None,
};

fn scene() -> Scene {
    let dir = tempfile::tempdir().expect("dir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    bound_project(&mut app, dir.path());
    let asked_by = app.window_subject();
    let board = dir.path().join("board.snxpcb");
    let mut docs = app.document_state;
    let engine = BoardEngine::new(empty_board(), 1);
    let pushed = docs.push_pcb_tab("board".into(), board.clone(), None, engine);
    assert!(pushed.is_ok(), "one tab per board");
    docs.mark_document_dirty(&board);
    Scene {
        docs,
        asked_by,
        board,
        dir,
    }
}

impl Scene {
    fn plain(&self, turn: SaveTurn) -> SaveRequest {
        SaveRequest::plain(self.board.clone(), self.asked_by.clone(), turn)
    }

    fn save_as(&self, target: &Path) -> SaveRequest {
        let target = target.to_path_buf();
        SaveRequest::save_as(self.board.clone(), target, self.asked_by.clone())
    }

    fn plan(
        &mut self,
        request: SaveRequest,
        answers: &Answers,
    ) -> anyhow::Result<SaveStep<BoardSaveWrite>> {
        self.docs.plan_board_save(
            request,
            BoardSaveAnswers {
                store: StoreAnswers {
                    has_store: answers.has_store,
                    is_binding: &|_| answers.is_binding,
                },
                left: LeftFolders {
                    source: answers.left.clone(),
                    target: answers.left.clone(),
                },
                ids: &mut SequentialIds::default(),
            },
        )
    }

    fn step(&mut self, request: SaveRequest, answers: &Answers) -> SaveStep<BoardSaveWrite> {
        self.plan(request, answers).expect("not refused")
    }

    fn write(&mut self, request: SaveRequest) -> BoardSaveWrite {
        match self.step(request, &IDLE) {
            SaveStep::Write(write) => *write,
            _ => panic!("it is written now"),
        }
    }

    fn refusal(&mut self, request: SaveRequest, answers: &Answers) -> String {
        let refused = self.plan(request, answers).err().expect("refused");
        format!("{refused:#}")
    }

    fn make_read_only(&mut self) {
        self.docs.boards.clear();
        self.docs.tabs.clear();
        let mut newer = empty_board();
        newer.unknown.newer_minor_source = Some("snxpcb/1.99".into());
        let engine = BoardEngine::new(newer, 1);
        let board = self.board.clone();
        let pushed = (self.docs).push_pcb_tab("board".into(), board, None, engine);
        assert!(pushed.is_ok());
    }
}

#[test]
fn a_board_that_is_written_carries_its_bytes_and_what_it_compares_with() {
    let mut s = scene();
    let loaded = ContentHash::of(b"loaded");
    (s.docs.document_saves).set_baseline(s.board.clone(), loaded);
    let request = s.plain(SaveTurn::Direct);
    let write = s.write(request);

    let board = s.docs.pcb_board(&s.board).expect("open").clone();
    let text = SnxPcb::new(board).write_string().expect("encode");
    assert_eq!(write.bytes, text.into_bytes());
    assert_eq!(write.target, s.board);
    assert_eq!(write.save_as_from, None);
    assert_eq!(write.expect, SaveExpect::Recorded);
    assert_eq!(write.recorded, Some(loaded));
    // Only planned: the token is taken after this.
    assert!(!s.docs.document_saves.is_store_writing(&s.board));
}

/// What moves its files refuses it before whether it is open or unsaved.
#[test]
fn a_board_that_may_not_start_is_refused_before_it_reads_as_saved() {
    let mut s = scene();
    s.docs.mark_document_clean(&s.board);
    let moved = Answers {
        left: Some(MovedProjectDir {
            old: s.dir.path().into(),
            new: "/w/moved".into(),
            fold: CaseFold::PRESERVE,
        }),
        ..IDLE
    };
    let request = s.plain(SaveTurn::Direct);
    let why = s.refusal(request, &moved);
    assert!(why.contains("/w/moved"), "{why}");

    let request = s.plain(SaveTurn::Direct);
    let clean = s.step(request, &BARE);
    assert!(matches!(clean, SaveStep::NothingToWrite), "asks no store");
}

/// A board no save may write is refused before it waits: it would be refused
/// only once the write or the bind it waited for ended.
#[test]
fn a_read_only_board_is_refused_before_it_waits() {
    let mut s = scene();
    s.make_read_only();
    s.docs.document_saves.store_write_started(&s.board);
    let binding = Answers {
        is_binding: true,
        ..IDLE
    };
    for answers in [IDLE, BARE, binding] {
        let request = s.plain(SaveTurn::Direct);
        let why = s.refusal(request, &answers);
        assert!(why.contains("read-only"), "{why}");
    }
    assert!(s.docs.take_saves_after_bind().is_empty());
}

#[test]
fn a_board_waits_for_the_store_as_a_sheet_does() {
    let mut s = scene();
    let binding = Answers {
        is_binding: true,
        ..IDLE
    };
    let request = s.plain(SaveTurn::Direct);
    let waits = s.step(request, &binding);
    assert!(matches!(waits, SaveStep::WaitsForBind));
    assert_eq!(s.docs.take_saves_after_bind().len(), 1, "kept");

    s.docs.document_saves.store_write_started(&s.board);
    let request = s.plain(SaveTurn::Direct);
    let queued = s.step(request, &IDLE);
    assert!(matches!(queued, SaveStep::Queued));

    let request = s.plain(SaveTurn::Direct);
    let why = s.refusal(request, &BARE);
    assert!(why.contains("no document store is installed"), "{why}");
}

#[test]
fn a_queued_save_of_a_closed_board_has_nothing_to_write() {
    let mut s = scene();
    s.docs.tabs.clear();
    // Done before it is checked: no reason refuses it any more.
    s.docs.branch_switch = Some(s.dir.path().into());
    let request = s.plain(SaveTurn::Queued(PathOpId::from_mark(1)));
    let done = s.step(request, &IDLE);
    assert!(matches!(done, SaveStep::NothingToWrite));

    s.docs.branch_switch = None;
    let request = s.plain(SaveTurn::Direct);
    let why = s.refusal(request, &IDLE);
    assert!(why.starts_with("no open PCB at "), "{why}");
}

/// Only a sheet's save is kept while its folder is asked about spellings.
#[test]
fn a_board_never_skips_the_spelling_question_unsaid() {
    for turn in [SaveTurn::Guarded, SaveTurn::AfterFolder] {
        let mut s = scene();
        let request = s.plain(turn);
        let why = s.refusal(request, &IDLE);
        assert!(why.contains("other spellings"), "{why}");
    }
}

#[test]
fn a_save_as_writes_a_clean_board_as_a_copy_of_its_own_id() {
    let mut s = scene();
    s.docs.mark_document_clean(&s.board);
    let target = s.dir.path().join("copy.snxpcb");
    let request = s.save_as(&target);
    let write = s.write(request);
    assert_eq!(write.expect, SaveExpect::Found);
    assert_eq!(write.recorded, None);
    assert_eq!(write.save_as_from.as_ref(), Some(&s.board));
    let text = std::str::from_utf8(&write.bytes).expect("text");
    let copy = SnxPcb::parse(text).expect("a board").board;
    let held = s.docs.pcb_board(&s.board).expect("open");
    assert_ne!(copy.uuid, held.uuid);
}
