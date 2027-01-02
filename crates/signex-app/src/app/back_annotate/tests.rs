use super::*;
use crate::test_scope::OwnLines;

#[test]
fn a_project_without_a_board_has_nothing_to_read() {
    let state = BackAnnotateState::new(ProjectId::test_id(1), "p.snxprj".into(), None);
    assert!(matches!(state.phase, Phase::NoBoard));
    assert!(state.ready_list().is_none());
}

#[test]
fn the_list_shows_only_once_ready() {
    let mut state = BackAnnotateState::new(
        ProjectId::test_id(1),
        "p.snxprj".into(),
        Some("b.snxpcb".into()),
    );
    assert!(matches!(state.phase, Phase::Opening));
    assert_eq!(state.board_name(), "b.snxpcb");
    state.list = Some(BackChangeList::default());
    assert!(state.ready_list().is_none(), "not while opening");
    state.phase = Phase::Ready;
    assert!(state.ready_list().is_some());
    assert_eq!((state.next_job(), state.next_job()), (1, 2));
}

/// #3489: an Execute refused by a sheet keeps the reason in Messages after
/// a long sheet path. Said directly: reaching a refusing write through the
/// dialog takes a board, a read and ticked rows.
#[test]
fn a_refused_execute_says_why_after_a_long_path() {
    use crate::app::sheet_write::SheetWriteRefusal;
    let sheet = crate::diagnostics::long_test_dir().join("annotated.snxsch");
    let (mut app, _task) = crate::app::Signex::new();
    let why = app.sheet_write_refusal_text(SheetWriteRefusal::ReadOnly(sheet.clone()));
    let caught = OwnLines::begin();

    let _task = app.refuse_back_annotate_execute(why);

    assert!(caught.said_whole(
        &sheet,
        "opened read-only (a newer format), so it cannot be changed."
    ));
}

/// #3491: the dialog's read says which library did not open, and why,
/// after its long path.
#[test]
fn a_library_that_did_not_open_says_why_after_a_long_path() {
    let (mut app, _task) = crate::app::Signex::new();
    let project = app.document_state.mint_project_id();
    let mut state = BackAnnotateState::new(project, "p.snxprj".into(), Some("b.snxpcb".into()));
    state.job = 1;
    app.ui_state.back_annotate = Some(Box::new(state));
    let library = crate::diagnostics::long_test_dir().join("Missing3491.snxlib");
    let read = BackRead {
        list: Default::default(),
        files: Default::default(),
        sheet_revisions: Vec::new(),
        loaded: Default::default(),
        stamps: Default::default(),
        library_errors: vec![(library.clone(), "not a library zq3491".into())],
        unread: Vec::new(),
    };

    let caught = OwnLines::begin();
    let _ = app.update(crate::app::Message::from(BackAnnotateMsg::Read {
        job: 1,
        result: Ok(Arc::new(read)),
    }));

    assert!(caught.said_whole(&library, "did not open: not a library zq3491"));
}
